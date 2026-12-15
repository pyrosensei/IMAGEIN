//! Inexpensive content and distortion estimates used during the search.
//! These aren't user-facing quality scales. The independent evaluation uses
//! SSIMULACRA2 on the whole picture at two viewing sizes.
use crate::Pixels;

/// Many identical neighbours plus very abrupt edges are typical of screen
/// grabs and text. A sparse scan keeps classification cheap on camera files.
pub fn graphic(p: &Pixels) -> bool {
    let stride = p.channels();
    let n = p.data.len() / stride;
    let mut flat = 0;
    let mut strong = 0;
    let mut total = 0;
    for i in (1..n).step_by((n / 48_000).max(1)) {
        let pair = &p.data[(i - 1) * stride..(i + 1) * stride];
        let d = (0..stride)
            .map(|c| pair[c].abs_diff(pair[c + stride]))
            .max()
            .unwrap();
        flat += usize::from(d == 0);
        strong += usize::from(d > 64);
        total += 1;
    }
    flat * 10 > total * 8 || flat * 4 > total && strong * 100 > total
}

/// Sample contiguous, block-aligned tiles, not a downscaled thumbnail. This
/// retains noise, real edge frequencies and a better estimate of coded size.
pub fn mosaic(src: &Pixels) -> Pixels {
    let tile = 80;
    let cols = (src.width / tile).clamp(1, 7);
    let rows = (src.height / tile).clamp(1, 7);
    let dx = tile.min(src.width);
    let dy = tile.min(src.height);
    let (width, height) = (cols * dx, rows * dy);
    let c = src.channels();
    let mut data = Vec::with_capacity(width as usize * height as usize * c);
    for row in 0..rows {
        let top = ((2 * row + 1) * src.height / rows - dy) / 2;
        for y in top..top + dy {
            for col in 0..cols {
                let left = ((2 * col + 1) * src.width / cols - dx) / 2;
                let i = (y * src.width + left) as usize * c;
                data.extend_from_slice(&src.data[i..i + dx as usize * c])
            }
        }
    }
    Pixels::packed(width, height, src.alpha, data)
}

/// Compare an actual decode against its source on the same pixel grid.
/// Penalize errors in luma differences across edges in addition to color.
/// Avoid full-sized floating-point planes by sampling pairs of neighbours.
pub fn distortion(src: &Pixels, out: &Pixels) -> f64 {
    let _time = crate::metrics::span(crate::metrics::Phase::Compare);
    if src.dims() != out.dims() || src.alpha != out.alpha {
        return f64::INFINITY;
    }
    let c = src.channels();
    let w = src.width as usize;
    let n = w * src.height as usize;
    if n < 2 {
        return 0.0;
    }
    let mut sum = 0u64;
    let mut count = 0u64;
    let step = (n / 105_000).max(1) | 1;
    let delta =
        |i: usize, k: usize| i32::from(src.data[i * c + k]) - i32::from(out.data[i * c + k]);
    for i in (0..n - 1).step_by(step) {
        let j = if (i % 2 == 0 || (i + 1).is_multiple_of(w)) && i + w < n {
            i + w
        } else {
            i + 1
        };
        let a = delta(i, 0);
        let b = delta(i, 1);
        let d = delta(i, 2);
        let edge = (a + 2 * b + d) - (delta(j, 0) + 2 * delta(j, 1) + delta(j, 2));
        sum += (a * a + 2 * b * b + d * d + edge * edge / 5) as u64;
        count += 1
    }
    sum as f64 / count as f64
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Artwork {
    Mixed,
    FewColors,
    Dominant,
}

/// Bound lossless trials to small, flat surfaces. A repeated background
/// with antialiased type can contain more than 256 distinct RGB values.
pub fn artwork(p: &Pixels) -> Artwork {
    if p.alpha || p.width * p.height > 2_500_000 {
        return Artwork::Mixed;
    }
    let _time = crate::metrics::span(crate::metrics::Phase::Sample);
    let pixels = p.data.as_chunks::<3>().0;
    let step = pixels.len().div_ceil(32768).max(1);
    let mut bins = [0u16; 4096];
    let mut count = 0;
    let mut flat = 0;
    let mut colors = std::collections::HashSet::with_capacity(257);
    for i in (0..pixels.len()).step_by(step) {
        let pixel = pixels[i];
        if colors.len() <= 256 {
            colors.insert(pixel);
        }
        let [r, g, b] = pixel.map(|v| usize::from(v >> 4));
        bins[(r << 8) | (g << 4) | b] += 1;
        count += 1;
        if !i.is_multiple_of(p.width as usize) && pixel == pixels[i - 1] {
            flat += 1;
        }
    }
    if flat * 5 < count * 3 {
        return Artwork::Mixed;
    }
    if colors.len() <= 256 {
        return Artwork::FewColors;
    }
    if i32::from(*bins.iter().max().unwrap()) * 3 > count * 2 {
        return Artwork::Dominant;
    }
    Artwork::Mixed
}

/// Relative error in the signed color and brightness changes across real
/// strokes. A blank margin cannot hide a lost line. Both axes contribute.
pub fn stroke_error(src: &Pixels, out: &Pixels) -> f64 {
    let _time = crate::metrics::span(crate::metrics::Phase::Compare);
    if src.dims() != out.dims() || src.alpha || out.alpha {
        return f64::INFINITY;
    }
    let width = src.width as usize;
    let a = src.data.as_chunks::<3>().0;
    let b = out.data.as_chunks::<3>().0;
    let mut signal = 0u64;
    let mut residual = 0u64;
    for i in 0..a.len() {
        for j in [
            if (i + 1).is_multiple_of(width) {
                a.len()
            } else {
                i + 1
            },
            i + width,
        ] {
            if j >= a.len() || a[i] == a[j] {
                continue;
            }
            let delta = |pixels: &[[u8; 3]]| -> [i32; 3] {
                std::array::from_fn(|c| i32::from(pixels[i][c]) - i32::from(pixels[j][c]))
            };
            let reference = delta(a);
            if reference.iter().all(|v| v.abs() < 12) {
                continue;
            }
            let actual = delta(b);
            let energy = |[r, g, b]: [i32; 3]| {
                let l = (r + 2 * g + b) / 4;
                (r * r + g * g + b * b + 2 * l * l) as u64
            };
            signal += energy(reference);
            residual += energy(std::array::from_fn(|c| reference[c] - actual[c]));
        }
    }
    residual as f64 / signal.max(1) as f64
}

/// Counter the softening of downsampling on photo edges. Modify *only* luma
/// using the original three rows, suppress low-amplitude noise and bound the
/// correction to avoid strong halos. Never sharpen text or transparent edges.
pub fn sharpen(p: &mut Pixels) {
    let divisor = 9i16;
    let w = p.width as usize;
    if p.alpha || w < 3 || p.height < 3 {
        return;
    }
    let mut rows = vec![0i16; w * 3];
    for y in 0..p.height as usize {
        let base = y % 3 * w;
        let top = (y + 1) % 3 * w;
        let mid = (y + 2) % 3 * w;
        for (i, rgb) in p.data[y * w * 3..(y + 1) * w * 3]
            .as_chunks::<3>()
            .0
            .iter()
            .enumerate()
        {
            rows[base + i] = (i16::from(rgb[0]) + 2 * i16::from(rgb[1]) + i16::from(rgb[2])) / 4;
        }
        if y < 2 {
            continue;
        }
        for x in 1..w - 1 {
            let d = 4 * rows[mid + x]
                - rows[mid + x - 1]
                - rows[mid + x + 1]
                - rows[top + x]
                - rows[base + x];
            let offset =
                (d.signum() * ((d.abs() - 6).max(0) + divisor / 2) / divisor).clamp(-10, 10);
            if offset != 0 {
                let i = ((y - 1) * w + x) * 3;
                for v in &mut p.data[i..i + 3] {
                    *v = (i16::from(*v) + offset).clamp(0, 255) as u8
                }
            }
        }
    }
}
/// Smaller is better. Compare a decoded, reprojected tile set to the same
/// regions at source resolution and at a reduced viewing size. Trim tile
/// joins so artificial seams do not dominate. Weight errors in sharp local
/// transitions, halos in smooth areas and color separately.
pub(crate) fn matched(src: &Pixels, decoded: &Pixels) -> Result<f64, String> {
    let _time = crate::metrics::span(crate::metrics::Phase::Compare);
    if src.alpha || decoded.alpha {
        return Ok(f64::INFINITY);
    }
    let projected;
    let restored = if src.dims() == decoded.dims() {
        decoded
    } else {
        projected = decoded.resized(src.width, src.height, None)?;
        &projected
    };
    let mut sum = 0.0;
    let mut count = 0;
    let w = src.width as usize;
    let luma = |b: &[u8], i: usize| (b[i] as i32 + 2 * b[i + 1] as i32 + b[i + 2] as i32 + 2) / 4;
    let a = &src.data;
    let b = &restored.data;
    for y in (2..src.height as usize - 2).step_by(2) {
        if !(5..75).contains(&(y % 80)) {
            continue;
        }
        for x in (2..w - 2).step_by(2) {
            if !(5..75).contains(&(x % 80)) {
                continue;
            }
            let i = (y * w + x) * 3;
            let ya = luma(a, i);
            let yb = luma(b, i);
            let e = ya - yb;
            let mut color = 0;
            for k in [0, 2] {
                color += (a[i + k] as i32 - b[i + k] as i32 - e).abs()
            }
            let mut gradient = 0;
            let mut ringing = 0;
            let mut texture = 0;
            for j in [i - 3, i + 3, i - 3 * w, i + 3 * w] {
                let d = ya - luma(a, j);
                let observed = yb - luma(b, j);
                gradient += (d - observed).abs();
                texture += d.abs();
                ringing += (observed.abs() - d.abs() - 2).max(0);
            }
            let mask = 1.0 + f64::from(texture.min(128)) * 0.018;
            sum += (f64::from(e.abs())
                + 0.18 * f64::from(color)
                + 0.12 * f64::from(gradient)
                + 0.10 * f64::from(ringing))
                / mask;
            count += 1;
        }
    }
    let small = |p: &Pixels| p.resized(src.width / 3, src.height / 3, None);
    let a = small(src)?;
    let b = small(decoded)?;
    let view = a
        .data
        .iter()
        .zip(&b.data)
        .map(|(&x, &y)| u64::from(x.abs_diff(y)))
        .sum::<u64>() as f64
        / a.data.len() as f64;
    Ok(sum / f64::from(count.max(1)) + 1.5 * view)
}
