//! QA only. Reads an sRGB reference and then consecutive comparisons at one resolution.
use fast_ssim2::{PixelFormat, PixelView, compute_ssimulacra2};
use std::io::{Read, stdin};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let arg: Vec<_> = std::env::args().collect();
    let (w, h) = (arg[1].parse::<u32>()?, arg[2].parse::<u32>()?);
    assert!(w > 0 && h > 0 && u64::from(w) * u64::from(h) <= 32_000_000);
    let stride = 3 * w as usize;
    let mut original = vec![0u8; stride * h as usize];
    let mut compared = original.clone();
    let mut input = stdin().lock();
    input.read_exact(&mut original)?;
    let reference = PixelView::new(&original, w, h, stride, PixelFormat::RGB8_SRGB)?;
    while input.read_exact(&mut compared).is_ok() {
        let candidate = PixelView::new(&compared, w, h, stride, PixelFormat::RGB8_SRGB)?;
        println!("{:.4}", compute_ssimulacra2(&reference, &candidate)?);
    }
    Ok(())
}
