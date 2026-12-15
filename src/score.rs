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
    Pixels {
        width,
        height,
        alpha: src.alpha,
        data,
    }
}

/// Compare an actual decode against its source on the same pixel grid.
/// Penalize errors in luma differences across edges in addition to color.
/// Avoid full-sized floating-point planes by sampling pairs of neighbours.
pub fn distortion(src: &Pixels, out: &Pixels) -> f64 {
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
        let j = if i % 2 == 0 && i + w < n {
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

/// Counter the softening of downsampling on photo edges. Modify *only* luma
/// using the original three rows, suppress low-amplitude noise and bound the
/// correction to avoid strong halos. Never sharpen text or transparent edges.
pub fn sharpen(p: &mut Pixels) {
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
            let offset = (d.signum() * ((d.abs() - 6).max(0) + 4) / 9).clamp(-10, 10);
            if offset != 0 {
                let i = ((y - 1) * w + x) * 3;
                for v in &mut p.data[i..i + 3] {
                    *v = (i16::from(*v) + offset).clamp(0, 255) as u8
                }
            }
        }
    }
}
