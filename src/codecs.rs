use crate::{
    Pixels, check,
    metrics::{Phase, span},
};
use libwebp_sys as wp;
use mozjpeg_rs::{Encoder, QuantTableIdx, Subsampling, TrellisConfig};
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
    dc: bool,
    cancel: &AtomicBool,
) -> Result<Vec<u8>, String> {
    let _time = span(Phase::Encode);
    check(cancel)?;
    if p.alpha {
        return Err("Choose a JPEG background.".into());
    }
    let e = if text {
        Encoder::baseline_optimized()
            .quality(q)
            .quant_tables(QuantTableIdx::PsnrHvsM)
            .subsampling(Subsampling::S444)
            .progressive(true)
            .overshoot_deringing(false)
    } else {
        photo_encoder(q, full_color, dc)
    };
    if text || full_color {
        e.encode_rgb_with_stop(&p.data, p.width, p.height, &Stop(cancel))
            .map_err(|_| "JPEG encoding stopped. Try a different limit.".into())
    } else {
        planar420(p, &e, cancel)
    }
}

fn photo_encoder(q: u8, full_color: bool, dc: bool) -> Encoder {
    // Keep AC trellis and optimized Huffman. DC trellis retains a second
    // coefficient frame (about 47 MiB at 8 MP in 4:2:0).
    // Retain it for small high-rate 4:4:4 images where the overhead is bounded.
    Encoder::baseline_optimized()
        .quality(q)
        .quant_tables(if full_color {
            QuantTableIdx::JpegAnnexK
        } else {
            QuantTableIdx::PsnrHvsM
        })
        .subsampling(if full_color {
            Subsampling::S444
        } else {
            Subsampling::S420
        })
        .trellis(TrellisConfig {
            dc_enabled: dc,
            ..Default::default()
        })
}

// Keep two rows of full-resolution chroma. Use the library's own color
// conversion and rounding, then its ordinary optimized two-pass encoder.
// The streaming encoder in 0.9.2 has a different quantization path.
fn planar420(p: &Pixels, encoder: &Encoder, cancel: &AtomicBool) -> Result<Vec<u8>, String> {
    Planar::new(p, cancel)?.write(encoder, cancel)
}
/// At full resolution the decoder can be released once these planes are ready.
/// Reuse the planes when changing just Q.
pub(crate) struct Planar {
    y: Vec<u8>,
    cb: Vec<u8>,
    cr: Vec<u8>,
    width: u32,
    height: u32,
}
impl Planar {
    pub(crate) fn new(p: &Pixels, cancel: &AtomicBool) -> Result<Self, String> {
        if p.alpha {
            return Err("JPEG needs an opaque image.".into());
        }
        use mozjpeg_rs::{color::convert_rgb_to_ycbcr_c_compat, sample::downsample_h2v2_rows};
        let (w, h) = (p.width as usize, p.height as usize);
        let stride = w.div_ceil(2);
        let mut y = vec![0; w * h];
        let mut cb = vec![0; stride * h.div_ceil(2)];
        let mut cr = vec![0; cb.len()];
        let mut u = vec![0; w * 2];
        let mut v = vec![0; w * 2];
        for (i, rows) in p.data.chunks(w * 6).enumerate() {
            check(cancel)?;
            let n = rows.len() / 3;
            let start = i * w * 2;
            convert_rgb_to_ycbcr_c_compat(
                rows,
                &mut y[start..start + n],
                &mut u[..n],
                &mut v[..n],
                n,
            );
            let second = n - w;
            let range = i * stride..(i + 1) * stride;
            downsample_h2v2_rows(&u[..w], &u[second..n], &mut cb[range.clone()]);
            downsample_h2v2_rows(&v[..w], &v[second..n], &mut cr[range]);
        }
        check(cancel)?;
        Ok(Self {
            y,
            cb,
            cr,
            width: p.width,
            height: p.height,
        })
    }
    pub(crate) fn encode(&self, q: u8, cancel: &AtomicBool) -> Result<Vec<u8>, String> {
        let _time = span(Phase::Encode);
        check(cancel)?;
        self.write(&photo_encoder(q, false, false), cancel)
    }
    fn write(&self, encoder: &Encoder, cancel: &AtomicBool) -> Result<Vec<u8>, String> {
        let mut out = Budget {
            bytes: Vec::new(),
            max: usize::MAX,
            overflow: false,
            cancel,
        };
        let result = encoder.encode_ycbcr_planar_to_writer(
            &self.y,
            &self.cb,
            &self.cr,
            self.width,
            self.height,
            &mut out,
        );
        check(cancel)?;
        result.map_err(|_| "JPEG encoding stopped. Try a different limit.")?;
        Ok(out.bytes)
    }
}

#[test]
fn banded_color_input_matches_the_stock_encoder() {
    let stop = AtomicBool::new(false);
    let e = Encoder::baseline_optimized()
        .trellis(TrellisConfig {
            dc_enabled: false,
            ..Default::default()
        })
        .quant_tables(QuantTableIdx::PsnrHvsM)
        .quality(73)
        .subsampling(Subsampling::S420);
    for (w, h) in [
        (1u32, 1u32),
        (1, 67),
        (83, 1),
        (121, 143),
        (512, 217),
        (1970, 128),
    ] {
        let data = (0..w * h * 3)
            .map(|i| (i.wrapping_mul(71837u32) >> 7) as u8)
            .collect();
        let p = Pixels::packed(w, h, false, data);
        let reference = e.encode_rgb(&p.data, w, h).unwrap();
        let actual = planar420(&p, &e, &stop).unwrap();
        assert_eq!(actual, reference, "different RGB conversion for {w} × {h}");
    }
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
    webp_encode(p, q, near, photo, 65, cancel)
}

/// For sparse colored type the extra lossless search is often cheaper than
/// even one lossy search at several sizes. Effort here is not a lossy Q.
pub fn webp_art(p: &Pixels, cancel: &AtomicBool) -> Result<Vec<u8>, String> {
    webp_encode(p, None, 100, false, 96, cancel)
}
fn webp_encode(
    p: &Pixels,
    q: Option<u8>,
    near: u8,
    photo: bool,
    effort: u8,
    cancel: &AtomicBool,
) -> Result<Vec<u8>, String> {
    let _time = span(Phase::Encode);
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
            q.unwrap_or(effort) as f32,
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
    let _time = span(Phase::Encode);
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

/// Construct a palette in first-use order without quantization. Stop on
/// color 257. The proof still compares the decoded pixels before reporting
/// lossless. Transparent images stay on the full-alpha paths.
pub fn png_exact(p: &Pixels, max: usize, cancel: &AtomicBool) -> Result<Option<Vec<u8>>, String> {
    if p.alpha || p.width * p.height > 2_500_000 {
        return Ok(None);
    }
    let (indices, colors) = {
        let _time = span(Phase::Sample);
        let mut dict = std::collections::HashMap::with_capacity(256);
        let mut indices = Vec::with_capacity(p.data.len() / 3);
        let mut colors = Vec::with_capacity(768);
        let mut last = None;
        for (i, &pixel) in p.data.as_chunks::<3>().0.iter().enumerate() {
            if i.is_multiple_of(65536) {
                check(cancel)?;
            }
            if let Some((prev, idx)) = last
                && pixel == prev
            {
                indices.push(idx);
                continue;
            }
            let index = if let Some(&idx) = dict.get(&pixel) {
                idx
            } else {
                if dict.len() == 256 {
                    return Ok(None);
                }
                let idx = dict.len() as u8;
                colors.extend(pixel);
                dict.insert(pixel, idx);
                idx
            };
            last = Some((pixel, index));
            indices.push(index);
        }
        (indices, colors)
    };
    png_bytes(p, &indices, Some(&colors), max, cancel)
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

/// Sparse, opaque text only. At a tight limit an indexed color map followed
/// by reversible WebP coding can preserve glyphs better than chroma
/// subsampling or shrinking. This is still a *lossy* palette reduction.
pub fn webp_palette(
    p: &Pixels,
    cap: usize,
    full_size: usize,
    cancel: &AtomicBool,
) -> Result<Option<(Vec<u8>, u16)>, String> {
    use quantette::{
        color_map::IndexedColorMap,
        deps::palette::{Srgb, cast},
        wu::{BinnerU8x3, WuU8x3},
    };
    if p.alpha || p.width * p.height > 2_500_000 || cap.saturating_mul(5) < full_size {
        return Ok(None);
    }
    check(cancel)?;
    let pixels: &[Srgb<u8>] = cast::from_component_slice(&p.data);
    let wu = {
        let _time = span(Phase::Sample);
        WuU8x3::run_slice(pixels, BinnerU8x3::rgb()).map_err(|_| "Could not map colors.")?
    };
    // Power-of-two palette sizes allow more samples to share a coded unit.
    // Only try the largest palette when close to a lossless fit.
    for count in [64u16, 16, 4] {
        if count == 64 && (cap as f64) / (full_size as f64) < 0.90 {
            continue;
        }
        check(cancel)?;
        let (mapped, actual) = {
            let _time = span(Phase::Sample);
            let map = wu.color_map(count.try_into().map_err(|_| "Invalid palette size.")?);
            let palette = map.palette();
            let mut rgb = Vec::with_capacity(p.data.len());
            for chunk in pixels.chunks(65536) {
                check(cancel)?;
                for pixel in chunk {
                    let c = palette[map.palette_index(pixel) as usize];
                    rgb.extend([c.red, c.green, c.blue]);
                }
            }
            (
                Pixels::packed(p.width, p.height, false, rgb),
                palette.len() as u16,
            )
        };
        let bytes = webp_art(&mapped, cancel)?;
        if bytes.len() < cap {
            return Ok(Some((bytes, actual)));
        }
    }
    Ok(None)
}
