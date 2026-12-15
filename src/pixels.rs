//! One owned interleaved buffer per image. Opaque images never need a full RGBA copy.
use crate::Format;
use fast_image_resize::{
    ResizeOptions, Resizer,
    images::{TypedImage, TypedImageRef},
    pixels::{U8x3, U8x4},
};
use image::{DynamicImage, ImageDecoder, metadata::Orientation};
use sha2::{Digest, Sha256};
use std::io::Cursor;

#[derive(Debug, PartialEq)]
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub alpha: bool,
    pub data: Vec<u8>,
    pub(crate) detail: Option<crate::preview::Detail>,
}
pub type Crop = (f64, f64, f64, f64);

// Reserve 0 and 255 for actually transparent and actually opaque pixels.
// Ordinary rounding alone can erase a 16-bit image's only translucent pixel.
fn rgba8(image: DynamicImage) -> Vec<u8> {
    let color = |v: u16| ((u32::from(v) + 128) / 257) as u8;
    let alpha = |v: u16| match v {
        0 => 0,
        u16::MAX => 255,
        _ => color(v).clamp(1, 254),
    };
    let mut bytes = Vec::new();
    match image {
        DynamicImage::ImageRgba16(im) => {
            bytes.reserve_exact(im.as_raw().len());
            for &[r, g, b, a] in im.as_raw().as_chunks::<4>().0 {
                bytes.extend([color(r), color(g), color(b), alpha(a)])
            }
        }
        DynamicImage::ImageLumaA16(im) => {
            bytes.reserve_exact(im.as_raw().len() * 2);
            for &[l, a] in im.as_raw().as_chunks::<2>().0 {
                let v = color(l);
                bytes.extend([v, v, v, alpha(a)])
            }
        }
        other => return other.into_rgba8().into_raw(),
    }
    bytes
}

impl Pixels {
    pub fn digest(&self) -> [u8; 32] {
        let mut h = Sha256::new();
        h.update(self.width.to_be_bytes());
        h.update(self.height.to_be_bytes());
        h.update([u8::from(self.alpha)]);
        h.update(&self.data);
        h.finalize().into()
    }
    /// Capture the resampled alpha while the encoder input is still live.
    /// An opaque RGBA image and its compact RGB decode are equivalent.
    pub(crate) fn alpha_digest(&self) -> Option<[u8; 32]> {
        if !self.alpha {
            return None;
        }
        let mut hasher = Sha256::new();
        let mut alpha = [0u8; 4096];
        let mut opaque = true;
        for chunk in self.data.as_chunks::<4>().0.chunks(alpha.len()) {
            for (a, px) in alpha.iter_mut().zip(chunk) {
                *a = px[3];
                opaque &= *a == 255;
            }
            hasher.update(&alpha[..chunk.len()]);
        }
        (!opaque).then(|| hasher.finalize().into())
    }
    pub(crate) fn compact_alpha(&mut self) {
        if self.alpha && self.data.as_chunks::<4>().0.iter().all(|px| px[3] == 255) {
            for i in 0..self.data.len() / 4 {
                self.data.copy_within(i * 4..i * 4 + 3, i * 3);
            }
            self.data.truncate((self.width * self.height * 3) as usize);
            self.data.shrink_to_fit();
            self.alpha = false;
        }
    }
    pub(crate) fn packed(width: u32, height: u32, alpha: bool, data: Vec<u8>) -> Self {
        assert_eq!(
            data.len(),
            width as usize * height as usize * if alpha { 4 } else { 3 }
        );
        Self {
            width,
            height,
            data,
            alpha,
            detail: None,
        }
    }
    pub fn decode(data: &[u8]) -> Result<(Self, Format), String> {
        Self::decode_checked(data, &std::sync::atomic::AtomicBool::new(false))
    }
    pub(crate) fn decode_checked(
        data: &[u8],
        cancel: &std::sync::atomic::AtomicBool,
    ) -> Result<(Self, Format), String> {
        if data.len() > crate::limits::INPUT_MAX {
            return Err("The input limit is 64 MiB.".into());
        }
        Self::decode_frame(data, cancel)
    }
    /// Only for immutable encoded outputs produced in this job. Never use
    /// the larger decimal export ceiling to allocate from an input path.
    pub(crate) fn decode_output(
        data: &[u8],
        target: impl Into<Option<usize>>,
        cancel: &std::sync::atomic::AtomicBool,
    ) -> Result<(Self, Format), String> {
        if data.len() > crate::limits::ENCODED_MAX {
            return Err(crate::limits::OUTPUT_ERROR.into());
        }
        if data.is_empty()
            || target
                .into()
                .is_some_and(|n| data.len() >= n || n > crate::limits::OUTPUT_CEILING_MAX)
        {
            return Err("Output did not pass the size check.".into());
        }
        Self::decode_frame(data, cancel)
    }
    fn decode_frame(
        data: &[u8],
        cancel: &std::sync::atomic::AtomicBool,
    ) -> Result<(Self, Format), String> {
        crate::check(cancel)?;
        let bad = crate::input::BAD;
        let header = crate::Header::inspect(data)?;
        let f = header.format;
        let (w, h) = header.coded_size();
        let orientation = Orientation::from_exif(header.orientation).ok_or(bad)?;
        let mut image = match f {
            Format::Jpg => crate::jpeg::decode(data, w, h, cancel)?,
            Format::WebP => decode_webp(crate::input::riff(data)?, w, h).ok_or(bad)?,
            Format::Png => {
                // Bound parser scratch and ancillary data separately from the
                // already dimension-checked output frame.
                let mut limits = image::Limits::default();
                limits.max_image_width = Some(8192);
                limits.max_image_height = Some(8192);
                limits.max_alloc = Some(8 * 1024 * 1024);
                let decoder =
                    image::codecs::png::PngDecoder::with_limits(Cursor::new(data), limits)
                        .map_err(|_| bad)?;
                if decoder.dimensions() != (w, h) {
                    return Err(bad.into());
                }
                DynamicImage::from_decoder(decoder).map_err(|_| bad)?
            }
        };
        image.apply_orientation(orientation);
        let (width, height) = (image.width(), image.height());
        let alpha = image.color().has_alpha();
        let data = if alpha {
            rgba8(image)
        } else {
            image.into_rgb8().into_raw()
        };
        let mut packed = Self::packed(width, height, alpha, data);
        packed.compact_alpha();
        Ok((packed, f))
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
        if w == 0 || h == 0 || w.max(h) > 8192 || u64::from(w) * u64::from(h) > 32_000_000 {
            return Err("Choose a valid preview or output size.".into());
        }
        if let Some(detail) = &self.detail
            && (crop.is_some() || w > self.width || h > self.height)
        {
            return detail.decode()?.resized(w, h, crop);
        }
        self.scale(w, h, crop, false)
    }
    pub(crate) fn thumb(&self, edge: u32) -> Result<Self, String> {
        let (w, h) = self.aspect(edge.min(self.edge()));
        self.scale(w, h, None, true)
    }
    fn scale(&self, w: u32, h: u32, crop: Option<Crop>, thumbnail: bool) -> Result<Self, String> {
        let mut buf = vec![0; w as usize * h as usize * self.channels()];
        let mut options = ResizeOptions::new();
        if thumbnail {
            options = options.resize_alg(fast_image_resize::ResizeAlg::SuperSampling(
                fast_image_resize::FilterType::Bilinear,
                2,
            ));
        }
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
            detail: None,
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
            detail: None,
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
