//! One owned interleaved buffer per image. Opaque images never need a full RGBA copy.
use crate::Format;
use fast_image_resize::{
    ResizeOptions, Resizer,
    images::{TypedImage, TypedImageRef},
    pixels::{U8x3, U8x4},
};
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader};
use std::io::Cursor;

#[derive(Debug, PartialEq)]
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub alpha: bool,
    pub data: Vec<u8>,
}
pub type Crop = (f64, f64, f64, f64);

impl Pixels {
    pub fn decode(data: &[u8]) -> Result<(Self, Format), String> {
        let bad = "This picture is damaged or incomplete. Try a different file.";
        let f = match image::guess_format(data) {
            Ok(ImageFormat::Jpeg) => Format::Jpg,
            Ok(ImageFormat::Png) => Format::Png,
            Ok(ImageFormat::WebP) => Format::WebP,
            _ => return Err("Open one still JPEG, PNG or WebP picture.".into()),
        };
        let cursor = Cursor::new(data);
        let animated = match f {
            Format::Png => image::codecs::png::PngDecoder::new(cursor)
                .map_err(|_| bad)?
                .is_apng()
                .map_err(|_| bad)?,
            Format::WebP => image::codecs::webp::WebPDecoder::new(cursor)
                .map_err(|_| bad)?
                .has_animation(),
            Format::Jpg => false,
        };
        if animated {
            return Err("Animation would be lost. Choose a still picture.".into());
        }
        let mut decoder = ImageReader::with_format(Cursor::new(data), f.image())
            .into_decoder()
            .map_err(|_| bad)?;
        let (w, h) = decoder.dimensions();
        if w == 0 || h == 0 || w.max(h) > 8192 || u64::from(w) * u64::from(h) > 32_000_000 {
            return Err("Choose up to 32 MP and 8192 pixels per edge.".into());
        }
        let orientation = decoder
            .orientation()
            .map_err(|_| "Could not read orientation.")?;
        let mut image = if f == Format::WebP {
            // Use libwebp's chroma upsampler for the same result as a browser.
            decode_webp(data, w, h).ok_or(bad)?
        } else {
            DynamicImage::from_decoder(decoder).map_err(|_| bad)?
        };
        image.apply_orientation(orientation);
        let (width, height) = (image.width(), image.height());
        let (alpha, data) = if image.color().has_alpha() {
            let mut raw = image.into_rgba8().into_raw();
            if raw.as_chunks::<4>().0.iter().any(|p| p[3] != 255) {
                (true, raw)
            } else {
                for i in 0..raw.len() / 4 {
                    raw.copy_within(i * 4..i * 4 + 3, i * 3)
                }
                raw.truncate((width * height * 3) as usize);
                raw.shrink_to_fit();
                (false, raw)
            }
        } else {
            (false, image.into_rgb8().into_raw())
        };
        Ok((
            Self {
                width,
                height,
                alpha,
                data,
            },
            f,
        ))
    }
    pub fn dims(&self) -> (u32, u32) {
        (self.width, self.height)
    }
    pub fn channels(&self) -> usize {
        if self.alpha { 4 } else { 3 }
    }
    pub fn edge(&self) -> u32 {
        self.width.max(self.height)
    }
    /// The same alpha-aware Lanczos3 kernel is used for output and fit-to-window.
    pub fn resized(&self, w: u32, h: u32, crop: Option<Crop>) -> Result<Self, String> {
        let mut buf = vec![0; w as usize * h as usize * self.channels()];
        let mut options = ResizeOptions::new();
        if let Some((x, y, cw, ch)) = crop {
            options = options.crop(x, y, cw, ch)
        }
        let mut r = Resizer::new();
        let err = "Could not resize this picture.";
        macro_rules! run {
            ($kind:ty) => {
                r.resize_typed(
                    &TypedImageRef::<$kind>::from_buffer(self.width, self.height, &self.data)
                        .map_err(|_| err)?,
                    &mut TypedImage::<$kind>::from_buffer(w, h, &mut buf).map_err(|_| err)?,
                    &options,
                )
                .map_err(|_| err)?
            };
        }
        if self.alpha {
            run!(U8x4)
        } else {
            run!(U8x3)
        }
        Ok(Self {
            width: w,
            height: h,
            alpha: self.alpha,
            data: buf,
        })
    }
    pub fn on_white(&self) -> Self {
        debug_assert!(self.alpha);
        let mut rgb = Vec::with_capacity(self.data.len() / 4 * 3);
        for p in self.data.as_chunks::<4>().0 {
            for c in &p[..3] {
                rgb.push(255 - (((255 - u32::from(*c)) * u32::from(p[3]) + 127) / 255) as u8)
            }
        }
        Self {
            width: self.width,
            height: self.height,
            alpha: false,
            data: rgb,
        }
    }
    /// Normalized focus makes the two views comparable even when the copy shrinks.
    pub fn aspect(&self, edge: u32) -> (u32, u32) {
        let long = self.edge();
        let scale = |n: u32| ((n * edge + long / 2) / long).max(1);
        (scale(self.width), scale(self.height))
    }
}

fn decode_webp(data: &[u8], w: u32, h: u32) -> Option<DynamicImage> {
    use libwebp_sys as wp;
    let mut info = std::mem::MaybeUninit::uninit();
    // SAFETY: the input remains valid for both synchronous calls. Check the
    // dimensions against the already bounded header before allocating. Both
    // Into functions get the exact writable capacity and packed row stride.
    unsafe {
        let status = wp::WebPGetFeaturesInternal(
            data.as_ptr(),
            data.len(),
            info.as_mut_ptr(),
            wp::WEBP_DECODER_ABI_VERSION as i32,
        );
        if status != wp::VP8StatusCode::VP8_STATUS_OK {
            return None;
        }
        let info = info.assume_init();
        if info.width as u32 != w || info.height as u32 != h || info.has_animation != 0 {
            return None;
        }
        let alpha = info.has_alpha != 0;
        let stride = if alpha { w * 4 } else { w * 3 };
        let mut raw = vec![0u8; (stride * h) as usize];
        let decode = if alpha {
            wp::WebPDecodeRGBAInto
        } else {
            wp::WebPDecodeRGBInto
        };
        if decode(
            data.as_ptr(),
            data.len(),
            raw.as_mut_ptr(),
            raw.len(),
            stride as i32,
        )
        .is_null()
        {
            return None;
        }
        Some(if alpha {
            DynamicImage::ImageRgba8(image::ImageBuffer::from_raw(w, h, raw)?)
        } else {
            DynamicImage::ImageRgb8(image::ImageBuffer::from_raw(w, h, raw)?)
        })
    }
}
