//! A Fit is always made from decoded, orientation-corrected source pixels.
//! Never resample a prior attempt. The bytes decoded for proofing go to disk unchanged.
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, RgbImage, imageops::FilterType};
use jpeg_encoder::{ColorType, Encoder};
use std::{
    borrow::Cow,
    fs,
    io::{Cursor, Read, Write},
    path::Path,
};

pub struct Photo {
    pub pixels: RgbImage,
    pub size: usize,
    pub transparent: bool,
}
pub struct Proof {
    pub pixels: RgbImage,
    pub bytes: Vec<u8>,
    pub quality: u8,
    ceiling: usize,
}

pub fn limit(text: &str) -> Option<usize> {
    if !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse::<usize>()
        .ok()
        .filter(|n| (1..=99999).contains(n))
        .map(|n| n * 1000)
}

impl Photo {
    pub fn open(path: &Path) -> Result<Self, String> {
        let mut bytes = Vec::new();
        const MAX: u64 = 64 * 1024 * 1024;
        fs::File::open(path)
            .and_then(|f| f.take(MAX + 1).read_to_end(&mut bytes))
            .map_err(|_| "Could not read this file. Check its location and permissions.")?;
        if bytes.len() as u64 > MAX {
            return Err("Choose a file under 64 MiB.".into());
        }
        let format = image::guess_format(&bytes).map_err(|_| "Choose a JPEG or PNG image.")?;
        if !matches!(format, ImageFormat::Jpeg | ImageFormat::Png) {
            return Err("Choose a JPEG or PNG image.".into());
        }
        if format == ImageFormat::Png
            && image::codecs::png::PngDecoder::new(Cursor::new(&bytes))
                .is_ok_and(|d| d.is_apng().unwrap_or(true))
        {
            return Err("Choose a still PNG. Animation would be lost.".into());
        }
        let size = bytes.len();
        let damaged = "Could not decode this picture. Try a different JPEG or PNG.";
        let mut decoder = ImageReader::with_format(Cursor::new(bytes), format)
            .into_decoder()
            .map_err(|_| damaged)?;
        let (w, h) = decoder.dimensions();
        if w.max(h) > 8192 || u64::from(w) * u64::from(h) > 32_000_000 {
            return Err("Choose up to 32 MP and 8192 pixels per edge.".into());
        }
        let rotation = decoder
            .orientation()
            .map_err(|_| "Could not read the photo orientation.")?;
        let mut img = DynamicImage::from_decoder(decoder).map_err(|_| damaged)?;
        img.apply_orientation(rotation);
        let mut transparent = false;
        let pixels = if img.color().has_alpha() {
            let mut rgba = img.into_rgba8();
            for p in rgba.pixels_mut() {
                let alpha = u32::from(p[3]);
                if alpha < 255 {
                    transparent = true;
                    for c in &mut p.0[..3] {
                        *c = (255 - ((255 - u32::from(*c)) * alpha + 127) / 255) as u8;
                    }
                }
            }
            DynamicImage::ImageRgba8(rgba).into_rgb8()
        } else {
            img.into_rgb8()
        };
        Ok(Self {
            pixels,
            size,
            transparent,
        })
    }

    /// Keep dimensions until even the quality floor fails. A conservative
    /// area estimate avoids repeated encodes of multi-megapixel images.
    pub fn fit(
        &self,
        ceiling: usize,
        white: bool,
        cancel: impl Fn() -> bool,
    ) -> Result<Proof, String> {
        if self.transparent && !white {
            return Err("JPEG needs a solid background.".into());
        }
        let (w, h) = self.pixels.dimensions();
        let longest = w.max(h);
        let floor = longest.min(256);
        let mut edge = longest;
        loop {
            if cancel() {
                return Err("Cancelled".into());
            }
            let scaled = |v: u32| ((v * edge + longest / 2) / longest).max(1);
            let pixels = if edge == longest {
                Cow::Borrowed(&self.pixels)
            } else {
                Cow::Owned(image::imageops::resize(
                    &self.pixels,
                    scaled(w),
                    scaled(h),
                    FilterType::Triangle,
                ))
            };
            let encode = |q: u8| -> Result<Vec<u8>, String> {
                if cancel() {
                    return Err("Cancelled".into());
                }
                let mut out = Vec::new();
                Encoder::new(&mut out, q)
                    .encode(
                        &pixels,
                        pixels.width() as u16,
                        pixels.height() as u16,
                        ColorType::Rgb,
                    )
                    .map_err(|_| "Could not encode this image.")?;
                Ok(out)
            };
            let mut quality = 55;
            let mut bytes = encode(quality)?;
            if bytes.len() < ceiling {
                let mut upper = 96;
                while quality + 1 < upper {
                    let q = (quality + upper) / 2;
                    let trial = encode(q)?;
                    if trial.len() < ceiling {
                        bytes = trial;
                        quality = q
                    } else {
                        upper = q
                    }
                }
                let decoded = image::load_from_memory_with_format(&bytes, ImageFormat::Jpeg)
                    .map_err(|_| "JPEG check failed.")?
                    .into_rgb8();
                if decoded.dimensions() != pixels.dimensions() {
                    return Err("JPEG dimensions changed unexpectedly.".into());
                }
                return Ok(Proof {
                    pixels: decoded,
                    bytes,
                    quality,
                    ceiling,
                });
            }
            if edge == floor {
                return Err(
                    "Too small for a readable copy. Raise the limit or try a simpler picture."
                        .into(),
                );
            }
            let ratio = (ceiling as f64 / bytes.len() as f64).sqrt() * 0.94;
            edge = ((edge as f64 * ratio) as u32).clamp(floor, edge - 1);
        }
    }
}

impl Proof {
    pub fn save(&self, path: &Path) -> Result<(), String> {
        if !path
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case("jpg") || s.eq_ignore_ascii_case("jpeg"))
        {
            return Err("Choose a new .jpg or .jpeg filename.".into());
        }
        if self.bytes.len() >= self.ceiling {
            return Err("Size check failed.".into());
        }
        let mut file = fs::File::create_new(path).map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                "File already exists. Choose a new name."
            } else {
                "Cannot create file here. Choose another folder."
            }
        })?;
        file.write_all(&self.bytes)
            .and_then(|_| file.sync_all())
            .map_err(|_| "Write failed. An incomplete copy may remain.")?;
        drop(file);
        let saved = fs::read(path).map_err(|_| "Cannot verify the saved file.")?;
        if saved != self.bytes
            || !image::load_from_memory_with_format(&saved, ImageFormat::Jpeg).is_ok_and(|im| {
                im.width() == self.pixels.width() && im.height() == self.pixels.height()
            })
        {
            return Err("Saved copy failed verification. Do not use it.".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn noise() -> Photo {
        let mut seed = 23u32;
        let pixels = RgbImage::from_fn(600, 400, |_, _| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let [_, r, g, b] = seed.to_be_bytes();
            image::Rgb([r, g, b])
        });
        Photo {
            pixels,
            size: 0,
            transparent: false,
        }
    }
    #[test]
    fn decimal_ceiling() {
        assert_eq!(limit("200"), Some(200000));
        for s in ["", "0", "+200", "3.2", "-1", "99999999999999999999999"] {
            assert_eq!(limit(s), None)
        }
    }
    #[test]
    fn strict_boundary() {
        let photo = noise();
        let a = photo.fit(999999, false, || false).unwrap();
        let b = photo.fit(a.bytes.len(), false, || false).unwrap();
        assert!(b.bytes.len() < a.bytes.len());
        assert_eq!(b.pixels.dimensions(), (600, 400))
    }
    #[test]
    fn no_crop() {
        let p = noise().fit(30000, false, || false).unwrap();
        assert!(p.bytes.len() < 30000);
        let (w, h) = p.pixels.dimensions();
        assert!(w < 600 && (w * 2).abs_diff(h * 3) <= 2);
    }
    #[test]
    fn impossible_and_cancel() {
        assert!(noise().fit(1000, false, || false).is_err());
        assert!(noise().fit(200000, false, || true).is_err());
    }
    #[test]
    fn alpha_requires_consent() {
        let mut photo = noise();
        photo.transparent = true;
        assert!(photo.fit(200000, false, || false).is_err());
        let checked = photo.fit(200000, true, || false).unwrap();
        assert_eq!(
            checked.pixels,
            image::load_from_memory(&checked.bytes).unwrap().into_rgb8()
        );
    }
    #[test]
    fn jpeg_extension_required() {
        assert!(
            noise()
                .fit(200000, false, || false)
                .unwrap()
                .save(Path::new("wrong.png"))
                .is_err()
        );
    }
    #[test]
    fn protect_existing() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("fits-test-{}.jpg", std::process::id()));
        let photo = noise();
        let first = photo.fit(200000, false, || false).unwrap();
        first.save(&path).unwrap();
        assert!(
            photo
                .fit(50000, false, || false)
                .unwrap()
                .save(&path)
                .is_err()
        );
        assert_eq!(fs::read(&path).unwrap(), first.bytes);
        fs::remove_file(path).unwrap();
    }
}
