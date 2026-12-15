use crate::{Pixels, check};
use libwebp_sys as wp;
use mozjpeg_rs::{Encoder, QuantTableIdx, Subsampling};
use std::io::{self, Write};
use std::sync::atomic::{AtomicBool, Ordering};

struct Stop<'a>(&'a AtomicBool);
impl enough::Stop for Stop<'_> {
    fn check(&self) -> Result<(), enough::StopReason> {
        if self.0.load(Ordering::Relaxed) {
            Err(enough::StopReason::Cancelled)
        } else {
            Ok(())
        }
    }
}

/// Optimized sequential scans avoid buffering a progressive scan set and did
/// particularly well in the low-rate photo sweep. Full chroma for small text.
pub fn jpeg(
    p: &Pixels,
    q: u8,
    text: bool,
    full_color: bool,
    cancel: &AtomicBool,
) -> Result<Vec<u8>, String> {
    check(cancel)?;
    if p.alpha {
        return Err("Choose a JPEG background.".into());
    }
    let mut e = Encoder::baseline_optimized()
        .quality(q)
        .quant_tables(if full_color && !text {
            QuantTableIdx::JpegAnnexK
        } else {
            QuantTableIdx::PsnrHvsM
        })
        .subsampling(if text || full_color {
            Subsampling::S444
        } else {
            Subsampling::S420
        });
    if text {
        e = e.progressive(true).overshoot_deringing(false);
    }
    e.encode_rgb_with_stop(&p.data, p.width, p.height, &Stop(cancel))
        .map_err(|_| "JPEG encoding stopped. Try a different limit.".into())
}

unsafe extern "C" fn progress(_: i32, p: *const wp::WebPPicture) -> i32 {
    // SAFETY: user_data points to the caller's live flag for the synchronous encode.
    let flag = unsafe { &*((*p).user_data.cast::<AtomicBool>()) };
    (!flag.load(Ordering::Relaxed)) as i32
}

pub fn webp(
    p: &Pixels,
    q: Option<u8>,
    near: u8,
    photo: bool,
    cancel: &AtomicBool,
) -> Result<Vec<u8>, String> {
    check(cancel)?;
    let (w, h) = (p.width, p.height);
    if w == 0
        || h == 0
        || w > 8192
        || h > 8192
        || p.data.len() != w as usize * h as usize * p.channels()
    {
        return Err("Invalid WebP input dimensions.".into());
    }
    // SAFETY: use the encoder ABI version for both initializers. Imports copy
    // validated packed rows, and WebPEncode joins its workers before returning.
    // Neither the writer, the progress flag nor the picture escapes the call.
    unsafe {
        let mut config = std::mem::MaybeUninit::uninit();
        let mut picture = std::mem::MaybeUninit::uninit();
        let mut writer = std::mem::MaybeUninit::uninit();
        let ver = wp::WEBP_ENCODER_ABI_VERSION as i32;
        if wp::WebPConfigInitInternal(
            config.as_mut_ptr(),
            wp::WebPPreset::WEBP_PRESET_DEFAULT,
            q.unwrap_or(65) as f32,
            ver,
        ) == 0
            || wp::WebPPictureInitInternal(picture.as_mut_ptr(), ver) == 0
        {
            return Err("WebP initialization failed.".into());
        }
        let mut config = config.assume_init();
        let mut picture = picture.assume_init();
        config.lossless = q.is_none() as i32;
        config.near_lossless = near.into();
        config.exact = p.alpha as i32;
        config.alpha_quality = 100;
        config.method = if q.is_none() {
            1
        } else if photo {
            6
        } else {
            4
        };
        config.thread_level = 1;
        config.filter_strength = 22;
        config.sns_strength = if photo { 50 } else { 55 };
        if wp::WebPValidateConfig(&config) == 0 {
            return Err("Invalid WebP options.".into());
        }
        picture.width = w as i32;
        picture.height = h as i32;
        picture.use_argb = config.lossless;
        wp::WebPMemoryWriterInit(writer.as_mut_ptr());
        let mut writer = writer.assume_init();
        picture.writer = Some(wp::WebPMemoryWrite);
        picture.custom_ptr = std::ptr::addr_of_mut!(writer).cast();
        picture.progress_hook = Some(progress);
        picture.user_data = std::ptr::from_ref(cancel).cast_mut().cast();
        let ok = if p.alpha {
            wp::WebPPictureImportRGBA(&mut picture, p.data.as_ptr(), (4 * w) as i32)
        } else {
            wp::WebPPictureImportRGB(&mut picture, p.data.as_ptr(), (3 * w) as i32)
        };
        let result = if ok != 0
            && wp::WebPEncode(&config, &mut picture) != 0
            && writer.size != 0
            && !writer.mem.is_null()
        {
            Ok(std::slice::from_raw_parts(writer.mem, writer.size).to_vec())
        } else {
            Err("Could not encode a WebP copy.".into())
        };
        wp::WebPPictureFree(&mut picture);
        wp::WebPMemoryWriterClear(&mut writer);
        result
    }
}

/// Stop DEFLATE once a trial cannot win. A gigapixel-style scratch buffer
/// or a complete oversized PNG is unnecessary to prove it exceeds the cap.
struct Budget<'a> {
    bytes: Vec<u8>,
    max: usize,
    overflow: bool,
    cancel: &'a AtomicBool,
}
impl Write for Budget<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(io::Error::other("cancelled"));
        }
        if self.bytes.len() + buf.len() >= self.max {
            self.overflow = true;
            return Err(io::Error::other("size limit"));
        }
        self.bytes.extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
fn png_bytes(
    p: &Pixels,
    raw: &[u8],
    palette: Option<&[u8]>,
    max: usize,
    cancel: &AtomicBool,
) -> Result<Option<Vec<u8>>, String> {
    let mut out = Budget {
        bytes: Vec::new(),
        max,
        overflow: false,
        cancel,
    };
    let result = (|| -> Result<(), png::EncodingError> {
        let mut encoder = png::Encoder::new(&mut out, p.width, p.height);
        encoder.set_compression(png::Compression::Balanced);
        if let Some(colors) = palette {
            encoder.set_filter(png::Filter::NoFilter);
            encoder.set_color(png::ColorType::Indexed);
            encoder.set_palette(colors);
        } else {
            encoder.set_color(if p.alpha {
                png::ColorType::Rgba
            } else {
                png::ColorType::Rgb
            });
        }
        let mut writer = encoder.write_header()?;
        if p.width * p.height > 2_500_000 {
            let mut stream = writer.stream_writer_with_size(16 * 1024)?;
            stream.write_all(raw)?;
            stream.finish()?;
        } else {
            writer.write_image_data(raw)?
        }
        writer.finish()
    })();
    check(cancel)?;
    if out.overflow {
        return Ok(None);
    }
    result.map_err(|_| "Could not encode this PNG.")?;
    Ok(Some(out.bytes))
}
pub fn png_full(p: &Pixels, max: usize, cancel: &AtomicBool) -> Result<Option<Vec<u8>>, String> {
    png_bytes(p, &p.data, None, max, cancel)
}

/// Wu's histogram is bounded independently of pixel count. Index bytes are
/// allocated once per trial. Keep the alpha plane untouched for transparent PNG.
pub fn indexed(
    p: &Pixels,
    max: usize,
    text: bool,
    cancel: &AtomicBool,
) -> Result<Option<(Vec<u8>, u16)>, String> {
    use quantette::{
        color_map::IndexedColorMap,
        deps::palette::{Srgb, cast},
        wu::{BinnerU8x3, WuU8x3},
    };
    if p.alpha {
        return Ok(None);
    }
    let pixels: &[Srgb<u8>] = cast::from_component_slice(&p.data);
    let wu = WuU8x3::run_slice(pixels, BinnerU8x3::rgb())
        .map_err(|_| "Too many pixels for indexed PNG.")?;
    for count in [256u16, 160, 96, 64, 32, 16] {
        if count < 64 && !text {
            break;
        }
        check(cancel)?;
        let map = wu.color_map(count.try_into().map_err(|_| "Invalid palette size.")?);
        let indices: Vec<u8> = pixels.iter().map(|px| map.palette_index(px)).collect();
        let palette = map.palette();
        if let Some(bytes) = png_bytes(
            p,
            &indices,
            Some(cast::into_component_slice(palette)),
            max,
            cancel,
        )? {
            return Ok(Some((bytes, palette.len() as u16)));
        }
    }
    Ok(None)
}
