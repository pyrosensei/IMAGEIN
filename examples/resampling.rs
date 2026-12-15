//! QA only. Run from the Fits directory with
//! cargo run --locked --offline --release --example resampling
//! Synthetic opaque RGB, no image files as input and no codec or sharpening.
//! The sample strips pair encoded sRGB on the left and linear light on the right.
use fast_image_resize::{
    FilterType, ResizeAlg, ResizeOptions, Resizer,
    images::{TypedImage, TypedImageRef},
    pixels::{U8x3, U16x3},
};
use image::{Rgb, RgbImage};
use std::{
    error::Error,
    fs::{self, File},
    io::Write,
    path::Path,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

const W: u32 = 4096;
const H: u32 = 2048;
const REPEATS: usize = 8;

// sRGB transfer functions from https://www.w3.org/TR/css-color-4/#color-conversion-code
// LUTs are computed once outside the timed trials. Both paths return sRGB8.
struct Transfer {
    to_linear: [u16; 256],
    to_srgb: Vec<u8>,
}
impl Transfer {
    fn new() -> Self {
        let to_linear = std::array::from_fn(|i| {
            let x = i as f64 / 255.;
            let y = if x <= 0.04045 {
                x / 12.92
            } else {
                ((x + 0.055) / 1.055).powf(2.4)
            };
            (y * 65535.).round() as u16
        });
        let to_srgb: Vec<_> = (0..=65535)
            .map(|v| {
                let x = v as f64 / 65535.;
                let y = if x <= 0.0031308 {
                    12.92 * x
                } else {
                    1.055 * x.powf(1. / 2.4) - 0.055
                };
                (y * 255.).round() as u8
            })
            .collect();
        for (i, v) in to_linear.iter().enumerate() {
            assert_eq!(to_srgb[*v as usize], i as u8);
        }
        Self { to_linear, to_srgb }
    }
}

fn fixture(scale: u32) -> RgbImage {
    // Six bands. Strokes are separated by 64 source pixels and cycle through
    // every possible offset relative to the destination sample grid.
    RgbImage::from_fn(W, H, |x, y| {
        let edge = x < W / 2 + scale / 2;
        let stroke = x % 64 == 32 + (x / 64) % scale;
        let code = match y * 6 / H {
            0 => {
                if (x + y).is_multiple_of(2) {
                    0
                } else {
                    255
                }
            }
            1 => {
                if edge {
                    0
                } else {
                    255
                }
            }
            2 => {
                if stroke {
                    0
                } else {
                    255
                }
            }
            3 => {
                if stroke {
                    255
                } else {
                    0
                }
            }
            4 => {
                if edge {
                    32
                } else {
                    192
                }
            }
            _ => ((x * 255 + (W - 1) / 2) / (W - 1)) as u8,
        };
        Rgb([code; 3])
    })
}

struct Trial {
    out: RgbImage,
    ms: f64,
    filter_ms: f64,
    scratch: usize,
    // Known pixel buffers and FIR's retained workspace. Excludes allocator,
    // coefficient tables, lookup tables, program code and all file I/O.
    buffer_bytes: usize,
}

fn resize(
    input: &RgbImage,
    scale: u32,
    linear: bool,
    lut: &Transfer,
) -> Result<Trial, Box<dyn Error>> {
    let (w, h) = (W / scale, H / scale);
    let nout = (w * h) as usize;
    let start = Instant::now();
    let mut resizer = Resizer::new();
    let opts = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Lanczos3));
    let (filter_ms, scratch, buffer_bytes, out) = if linear {
        let converted: Vec<U16x3> = input
            .as_raw()
            .as_chunks::<3>()
            .0
            .iter()
            .map(|p| U16x3::new(p.map(|v| lut.to_linear[v as usize])))
            .collect();
        let src = TypedImageRef::new(W, H, &converted)?;
        let mut dst = TypedImage::<U16x3>::new(w, h);
        let filter = Instant::now();
        resizer.resize_typed(&src, &mut dst, &opts)?;
        let filter_ms = filter.elapsed().as_secs_f64() * 1000.;
        let scratch = resizer.size_of_internal_buffers();
        let buffer_bytes = input.len() + (converted.len() + nout) * size_of::<U16x3>() + scratch;
        drop(resizer);
        drop(converted);
        let out: Vec<u8> = dst
            .pixels()
            .iter()
            .flat_map(|p| p.0.map(|v| lut.to_srgb[v as usize]))
            .collect();
        (filter_ms, scratch, buffer_bytes, out)
    } else {
        let src = TypedImageRef::<U8x3>::from_buffer(W, H, input.as_raw())?;
        let mut out = vec![0; nout * 3];
        let mut dst = TypedImage::<U8x3>::from_buffer(w, h, &mut out)?;
        let filter = Instant::now();
        resizer.resize_typed(&src, &mut dst, &opts)?;
        let filter_ms = filter.elapsed().as_secs_f64() * 1000.;
        let scratch = resizer.size_of_internal_buffers();
        let buffer_bytes = input.len() + out.len() + scratch;
        drop(resizer);
        (filter_ms, scratch, buffer_bytes, out)
    };
    Ok(Trial {
        out: RgbImage::from_raw(w, h, out).unwrap(),
        ms: start.elapsed().as_secs_f64() * 1000.,
        filter_ms,
        scratch,
        buffer_bytes,
    })
}

fn row(height: u32, band: u32) -> u32 {
    (2 * band + 1) * height / 12
}
fn stats(image: &RgbImage, scale: u32) -> [f64; 9] {
    let (width, height) = image.dimensions();
    let value = |band, x| f64::from(image[(x, row(height, band))][0]);
    let center = width / 2;
    let mean = |a: &[f64]| a.iter().sum::<f64>() / a.len() as f64;
    let checker: Vec<_> = (16..width - 16).map(|x| value(0, x)).collect();
    let peak = |band| {
        let phase_values: Vec<_> = (0..scale)
            .map(|phase| {
                // One sample per phase away from the left/right picture borders.
                let x = (64 * (8 + phase) + 32 + phase) / scale;
                (x - 3..=x + 3)
                    .map(|i| {
                        if band == 2 {
                            255. - value(band, i)
                        } else {
                            value(band, i)
                        }
                    })
                    .fold(0., f64::max)
            })
            .collect();
        mean(&phase_values)
    };
    let ramp: Vec<_> = (4..width - 4)
        .map(|x| {
            let src = (f64::from(x) + 0.5) * f64::from(scale) - 0.5;
            (value(5, x) - src * 255. / f64::from(W - 1)).abs()
        })
        .collect();
    [
        mean(&checker),
        value(1, center),
        peak(2),
        peak(3),
        value(4, center),
        32. - (center - 5..center)
            .map(|x| value(4, x))
            .fold(32., f64::min),
        (center + 1..=center + 5)
            .map(|x| value(4, x))
            .fold(192., f64::max)
            - 192.,
        mean(&ramp),
        ramp.iter().copied().fold(0., f64::max),
    ]
}

fn median(mut samples: Vec<f64>) -> f64 {
    samples.sort_by(f64::total_cmp);
    (samples[REPEATS / 2 - 1] + samples[REPEATS / 2]) / 2.
}

fn run(
    dir: &Path,
    scale: u32,
    lut: &Transfer,
    log: &mut File,
    summary: &mut File,
) -> Result<(), Box<dyn Error>> {
    let im = fixture(scale);
    let mut medians = [Vec::new(), Vec::new()];
    let mut filters = [Vec::new(), Vec::new()];
    let mut reference = [None, None];
    let mut strips = RgbImage::new(516, 192);
    for turn in 0..=REPEATS {
        for index in [turn % 2, 1 - turn % 2] {
            let name = if index == 0 {
                "encoded_u8"
            } else {
                "linear_u16"
            };
            let trial = resize(&im, scale, index == 1, lut)?;
            let m = stats(&trial.out, scale);
            let check = if index == 0 { 128. } else { 188. };
            assert!((m[0] - check).abs() <= 1. && (m[1] - check).abs() <= 1.);
            assert!(m[8] <= 2., "unexpected ramp error {m:?}");
            assert_eq!(*reference[index].get_or_insert(m), m);
            writeln!(
                log,
                "{scale},{name},{turn},{:.4},{:.4},{},{}",
                trial.ms, trial.filter_ms, trial.scratch, trial.buffer_bytes
            )?;
            if turn == 0 {
                // Untimed output evidence. Each band is sampled at its center.
                for (x, y, p) in strips.enumerate_pixels_mut() {
                    let base = index as u32 * 260;
                    if (base..base + 256).contains(&x) {
                        let sx = trial.out.width() / 2 - 128 + (x - base);
                        let sy = row(trial.out.height(), y / 32) - 16 + y % 32;
                        *p = trial.out[(sx, sy)]
                    } else if (256..260).contains(&x) {
                        *p = Rgb([101, 109, 113]);
                    }
                }
                continue;
            }
            medians[index].push(trial.ms);
            filters[index].push(trial.filter_ms);
            if turn == REPEATS {
                let total = median(std::mem::take(&mut medians[index]));
                let filter = median(std::mem::take(&mut filters[index]));
                let mib = trial.buffer_bytes as f64 / 1048576.;
                write!(summary, "{scale},{name},{total:.3},{filter:.3},{mib:.3}")?;
                for item in m {
                    write!(summary, ",{item:.4}")?
                }
                writeln!(summary)?;
                println!(
                    "{scale}x {name} median {total:.2} ms, kernel {filter:.2} ms, buffers {mib:.2} MiB, metrics {m:.3?}"
                );
            }
        }
    }
    strips.save(dir.join(format!("edges-{scale}x.png")))?;
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let root = Path::new(".lab/v03/resampling");
    fs::create_dir_all(root)?;
    let dir = root.join(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)?
            .as_millis()
            .to_string(),
    );
    fs::create_dir(&dir)?;
    let mut log = File::create_new(dir.join("timings.csv"))?;
    let mut summary = File::create_new(dir.join("summary.csv"))?;
    writeln!(
        log,
        "factor,method,run_zero_is_warmup,total_ms,kernel_ms,resize_workspace_bytes,known_buffer_bytes"
    )?;
    writeln!(
        summary,
        "factor,method,median_ms,median_kernel_ms,known_buffer_mib,checker_mean,half_pixel_edge,black_stroke_peak_delta,white_stroke_peak_delta,gray_edge,gray_undershoot,gray_overshoot,ramp_mae,ramp_max_error"
    )?;
    let lut = Transfer::new();
    for scale in [2, 4] {
        run(&dir, scale, &lut, &mut log, &mut summary)?;
    }
    println!("{}", dir.display());
    Ok(())
}
