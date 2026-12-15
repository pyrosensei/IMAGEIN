//! Inspect the same region on the oriented original grid in several encodes.
//! detail NEW.png X Y W H ORIGINAL COMPARISON [COMPARISON ...]
//! The left block always shows the source at 1:1. Blocks are separated by 8 px.
use imagein::Photo;
use std::{env, fs::File, io::BufWriter, path::Path};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if args.len() < 7 {
        return Err("detail NEW.png X Y W H ORIGINAL COMPARISON [COMPARISON ...]".into());
    }
    let x = args[1].parse::<u32>()?;
    let y = args[2].parse::<u32>()?;
    let w = args[3].parse::<u32>()?;
    let h = args[4].parse::<u32>()?;
    let cols = &args[5..];
    if w == 0 || h == 0 || w > 2048 || h > 2048 || cols.len() > 6 {
        return Err("Use up to 6 blocks and a crop at most 2048 by 2048.".into());
    }
    let width = (w + 8) * cols.len() as u32 - 8;
    let mut data = vec![38u8; (width * h * 3) as usize];
    let mut original = None;
    for (i, path) in cols.iter().enumerate() {
        let img = Photo::open(Path::new(path))?.pixels;
        let (sw, sh) = *original.get_or_insert(img.dims());
        if x.saturating_add(w) > sw || y.saturating_add(h) > sh {
            return Err("Crop outside the source.".into());
        }
        let sx = img.width as f64 / sw as f64;
        let sy = img.height as f64 / sh as f64;
        let roi = (x as f64 * sx, y as f64 * sy, w as f64 * sx, h as f64 * sy);
        let crop = img.resized(w, h, Some(roi))?;
        let rgb = if crop.alpha { crop.on_white() } else { crop };
        for (src, dst) in rgb
            .data
            .chunks_exact(w as usize * 3)
            .zip(data.chunks_exact_mut(width as usize * 3))
        {
            let start = i * (w as usize + 8) * 3;
            dst[start..start + src.len()].copy_from_slice(src)
        }
    }
    let out = BufWriter::new(File::create_new(&args[0])?);
    let mut enc = png::Encoder::new(out, width, h);
    enc.set_color(png::ColorType::Rgb);
    let mut writer = enc.write_header()?;
    writer.write_image_data(&data)?;
    writer.finish()?;
    Ok(())
}
