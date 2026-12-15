//! Budgeted rate control. Estimates only choose the next trial. A candidate
//! becomes eligible solely by counting its real, complete encoded bytes.
use crate::{Encoding, Format, Pixels, Request, check, codecs, score};
use std::sync::atomic::AtomicBool;

pub struct Candidate {
    pub bytes: Vec<u8>,
    pub dims: (u32, u32),
    pub format: Format,
    pub encoding: Encoding,
}

impl Candidate {
    fn new(p: &Pixels, format: Format, encoding: Encoding, bytes: Vec<u8>) -> Self {
        Self {
            bytes,
            dims: p.dims(),
            format,
            encoding,
        }
    }
}

struct Search<'a> {
    source: &'a Pixels,
    request: Request,
    cancel: &'a AtomicBool,
    graphic: bool,
    max: u32,
    min: u32,
}

pub fn fit(src: &Pixels, r: Request, edge: u32, cancel: &AtomicBool) -> Result<Candidate, String> {
    let white;
    let source = if src.alpha && r.format == Some(Format::Jpg) && r.white {
        white = src.on_white();
        &white
    } else {
        src
    };
    let search = Search {
        source,
        request: r,
        cancel,
        graphic: score::graphic(source),
        max: edge,
        min: if r.keep { edge } else { edge.min(256) },
    };
    if r.format == Some(Format::Png) {
        return search.png();
    }
    search.choose()
}

impl Search<'_> {
    fn fits(&self, bytes: &[u8]) -> bool {
        !bytes.is_empty() && bytes.len() < self.request.ceiling
    }
    fn ratio(&self, n: usize) -> f64 {
        (self.request.ceiling - 1) as f64 / n.max(1) as f64
    }
    fn scaled(&self, edge: u32, sharpen: bool) -> Result<Option<Pixels>, String> {
        check(self.cancel)?;
        if edge == self.source.edge() {
            return Ok(None);
        }
        let (w, h) = self.source.aspect(edge);
        let mut img = self.source.resized(w, h, None)?;
        if sharpen && !self.graphic {
            score::sharpen(&mut img)
        }
        Ok(Some(img))
    }
    fn cannot_fit(&self) -> String {
        if self.request.keep {
            "Too small at original dimensions. Raise the limit or allow resizing.".into()
        } else if self.request.quality.is_some() {
            "Too small at this quality. Choose Auto quality or raise the limit.".into()
        } else {
            "Too small for a clear copy. Increase the maximum or change format.".into()
        }
    }
    fn palette(&self, p: &Pixels) -> Result<Option<Candidate>, String> {
        Ok(
            codecs::indexed(p, self.request.ceiling, self.graphic, self.cancel)?
                .map(|(bytes, n)| Candidate::new(p, Format::Png, Encoding::Palette(n), bytes)),
        )
    }

    fn png(&self) -> Result<Candidate, String> {
        let mut edge = self.max;
        loop {
            let pixels = self.scaled(edge, false)?;
            let p = pixels.as_ref().unwrap_or(self.source);
            if let Some(bytes) = codecs::png_full(p, self.request.ceiling, self.cancel)? {
                return Ok(Candidate::new(p, Format::Png, Encoding::Lossless, bytes));
            }
            check(self.cancel)?;
            if let Some(result) = self.palette(p)? {
                return Ok(result);
            }
            if self.request.keep || edge == self.min {
                return Err(self.cannot_fit());
            }
            if !self.request.shrink_png {
                return Err(
                    "PNG needs fewer pixels. Allow PNG resizing, choose WebP or raise the limit."
                        .into(),
                );
            }
            let estimate = if p.alpha {
                1.25
            } else if self.graphic {
                0.10
            } else {
                0.32
            };
            let rate = self.request.ceiling as f64 / (p.width * p.height) as f64;
            edge = ((f64::from(edge) * (rate / estimate).sqrt().clamp(0.25, 0.90)) as u32)
                .max(self.min);
        }
    }
    fn choose(&self) -> Result<Candidate, String> {
        let r = self.request;
        let area = u64::from(self.source.width) * u64::from(self.source.height);
        let small = area <= 2_500_000;
        // Prefer a cheap, bounded palette trial for flat artwork. Judge the
        // actual decoded error, not just the number of colors in the palette.
        if r.format != Some(Format::Jpg)
            && r.quality.is_none()
            && (self.graphic || self.source.alpha)
            && small
        {
            let pixels = self.scaled(self.max, false)?;
            let p = pixels.as_ref().unwrap_or(self.source);
            if p.alpha
                && r.format.is_none()
                && let Some(bytes) = codecs::png_full(p, r.ceiling, self.cancel)?
            {
                return Ok(Candidate::new(p, Format::Png, Encoding::Lossless, bytes));
            }
            let rate = r.ceiling as f64 / (p.width * p.height) as f64;
            if p.alpha || rate > 0.31 {
                let bytes = codecs::webp(p, None, 100, false, self.cancel)?;
                if self.fits(&bytes) {
                    return Ok(Candidate::new(p, Format::WebP, Encoding::Lossless, bytes));
                }
            }
            if !p.alpha && r.format.is_none() {
                if rate > 0.115
                    && let Some(c) = self.palette(p)?
                    && score::distortion(p, &Pixels::decode(&c.bytes)?.0) < 16.0
                {
                    return Ok(c);
                }
                if rate > 0.175 {
                    return self.lossy(Format::Jpg, None);
                }
            }
            if !p.alpha && rate > 0.195 {
                let near = 60;
                let bytes = codecs::webp(p, None, near, false, self.cancel)?;
                if self.fits(&bytes) {
                    return Ok(Candidate::new(
                        p,
                        Format::WebP,
                        Encoding::NearLossless(near),
                        bytes,
                    ));
                }
            }
        }
        let sample = if !small && self.source.edge() == self.max {
            Some(score::mosaic(self.source))
        } else {
            None
        };
        let mut codec = r.format.unwrap_or(Format::WebP);
        // At medium/high rates optimized JPEG kept more camera detail across
        // our two high-resolution fixtures. For a tight budget, check whether
        // the content will still fit as a high-rate JPEG before using WebP.
        if r.format.is_none() && r.quality.is_none() && !self.source.alpha && !self.graphic {
            let p = sample.as_ref().unwrap_or(self.source);
            let (w, h) = self.source.aspect(self.max);
            let use_jpeg = if r.keep {
                // With scaling forbidden, medium-rate JPEG can fall deep into
                // the blocky low-Q regime. Check its actual cost at full size.
                self.predicted_bytes(p, Format::Jpg, 54)? < r.ceiling
            } else {
                r.ceiling * 50 >= w as usize * h as usize
                    || self.predicted_bytes(p, Format::Jpg, 67)? < r.ceiling
            };
            if use_jpeg {
                codec = Format::Jpg
            }
        }
        self.lossy(codec, sample.as_ref())
    }
    fn encode(&self, p: &Pixels, codec: Format, q: u8) -> Result<Vec<u8>, String> {
        check(self.cancel)?;
        match codec {
            Format::WebP => codecs::webp(p, Some(q), 100, !self.graphic, self.cancel),
            Format::Jpg => {
                let (w, h) = self.source.aspect(self.max);
                let full_color = self.request.ceiling * 3 >= w as usize * h as usize;
                codecs::jpeg(p, q, self.graphic, full_color, self.cancel)
            }
            Format::Png => unreachable!(),
        }
    }
    fn predicted_bytes(&self, sample: &Pixels, codec: Format, q: u8) -> Result<usize, String> {
        let bytes = self.encode(sample, codec, q)?.len();
        let overhead = if codec == Format::WebP { 120 } else { 500 };
        let scale = self.source.data.len() as f64 / sample.data.len() as f64;
        Ok((bytes.saturating_sub(overhead) as f64 * scale) as usize + overhead)
    }

    fn lossy(&self, codec: Format, sample: Option<&Pixels>) -> Result<Candidate, String> {
        let fixed = self.request.quality;
        let rate = self.request.ceiling as f64 / (self.source.width * self.source.height) as f64;
        let ideal = fixed.unwrap_or(match (codec, self.graphic) {
            (Format::Jpg, false) => {
                if rate < 0.019 {
                    58
                } else {
                    54
                }
            }
            (Format::Jpg, true) => match rate {
                r if r > 0.18 => 95,
                r if r > 0.12 => 90,
                r if r > 0.08 => 80,
                _ => 52,
            },
            (_, false) if self.request.keep => 70,
            (_, false) => 79,
            (_, true) => match rate {
                r if r > 0.135 => 98,
                r if r > 0.08 => 92,
                _ => 80,
            },
        });
        let mut edge = self.max;
        let mut first = ideal;
        if let Some(p) = sample {
            let ratio = self.ratio(self.predicted_bytes(p, codec, ideal)?);
            if self.request.keep && fixed.is_none() && codec == Format::WebP {
                first = if (0.84..=1.12).contains(&ratio) {
                    ideal
                } else if ratio > 1.12 {
                    (75. + (ratio / 1.12).ln() * 18.).round().clamp(75., 99.) as u8
                } else {
                    guess(ideal, ratio, codec)
                };
            } else if !self.graphic && ratio < 1.0 {
                let exponent = if codec == Format::WebP { 0.68 } else { 0.64 };
                edge = ((f64::from(self.max) * ratio.powf(exponent)).round() as u32)
                    .clamp(self.min, self.max);
            } else if fixed.is_none() {
                first = if ratio >= 1.0 && codec == Format::WebP {
                    (75.0 + ratio.ln() * 15.0).round().clamp(75.0, 98.0) as u8
                } else {
                    guess(ideal, ratio, codec)
                };
            }
        }
        // Bracket feasible dimensions. Fixed Q searches only scale. Auto
        // trades some rate for resolution, then optimizes Q at that scale.
        let mut high = self.max + 1;
        let mut best = None;
        let mut low = 0u32;
        let mut low_size = 0;
        let mut high_size = 0;
        for round in 0..9 {
            let scaled = self.scaled(edge, true)?;
            let p = scaled.as_ref().unwrap_or(self.source);
            let q = if round == 0 { first } else { ideal };
            let bytes = self.encode(p, codec, q)?;
            let count = bytes.len();
            let ratio = self.ratio(count);
            if self.fits(&bytes) {
                if fixed.is_none() {
                    if ratio > 1.32 && edge < self.max && round < 2 && high - edge > 16 {
                        best = Some(Candidate::new(p, codec, Encoding::Quality(q), bytes));
                        low = edge;
                        edge = ((edge as f64 * ratio.powf(0.53)) as u32).min(high - 1);
                        continue;
                    }
                    return self
                        .refine(p, codec, q, bytes)?
                        .or(best)
                        .ok_or_else(|| self.cannot_fit());
                }
                best = Some(Candidate::new(p, codec, Encoding::Quality(q), bytes));
                low = edge;
                low_size = count;
                if high <= low + 2 || ratio < 1.014 {
                    break;
                }
            } else {
                if fixed.is_none()
                    && (ratio >= 0.80 || edge == self.min || self.graphic || q > ideal)
                    && let Some(candidate) = self.refine(p, codec, q, bytes)?
                {
                    return Ok(candidate);
                }
                high = edge;
                high_size = count;
                if high <= self.min || high <= low + 2 {
                    break;
                }
            }
            // A fixed-Q search can use two measured lengths to estimate the
            // crossing instead of bisecting the entire resolution range.
            let predicted = if fixed.is_some() && low_size > 0 && high_size > low_size {
                let t =
                    (self.request.ceiling - 1 - low_size) as f64 / (high_size - low_size) as f64;
                low + ((high - low) as f64 * t.clamp(0.12, 0.88)).round() as u32
            } else {
                (edge as f64 * ratio.powf(0.61) * 0.98).round() as u32
            };
            edge = if low != 0 && (predicted <= low || predicted >= high) {
                low + (high - low) / 2
            } else {
                predicted.clamp(self.min.max(low + 1), high - 1)
            };
        }
        best.ok_or_else(|| self.cannot_fit())
    }

    /// Bracket Q using measured sizes. Don't assume monotonic output lengths
    /// across codec modes or trust an encoder's approximate target size.
    fn refine(
        &self,
        p: &Pixels,
        f: Format,
        mut q: u8,
        mut bytes: Vec<u8>,
    ) -> Result<Option<Candidate>, String> {
        let floor = if self.request.keep {
            8
        } else if self.graphic {
            24
        } else {
            18
        };
        let mut lo = 0;
        let mut hi = 101;
        let mut best = None;
        let mut previous: Option<(u8, f64)> = None;
        for _ in 0..10 {
            let ratio = self.ratio(bytes.len());
            if self.fits(&bytes) {
                lo = q;
                best = Some(Candidate::new(p, f, Encoding::Quality(q), bytes));
                if ratio < 1.012 || lo == 100 {
                    break;
                }
            } else {
                hi = q;
                if q <= floor {
                    break;
                }
            }
            if hi <= lo + 1 {
                break;
            }
            // Estimate the local log-size slope after the first step. Codec
            // knees around Q75 and Q95 make one constant step inaccurate.
            let next = if let Some((prev, last)) = previous
                && (last - ratio.ln()).abs() > 0.004
            {
                let slope = (f64::from(q) - f64::from(prev)) / (last - ratio.ln());
                (f64::from(q) + slope.clamp(4., 100.) * ratio.ln()).round() as u8
            } else {
                guess(q, ratio, f)
            };
            previous = Some((q, ratio.ln()));
            let min = floor.max(lo + 1);
            let max = hi - 1;
            if min > max {
                break;
            }
            q = next.clamp(min, max);
            bytes = self.encode(p, f, q)?;
        }
        Ok(best)
    }
}

fn guess(q: u8, ratio: f64, f: Format) -> u8 {
    let slope = match (f, q) {
        (_, 93..) => 6.0,
        (_, 85..) => 11.0,
        (Format::WebP, 76..) => 16.0,
        (Format::Jpg, 72..) => 20.0,
        (Format::WebP, _) => 44.0,
        _ => 39.0,
    };
    ((f64::from(q) + ratio.ln() * slope).round() as u8).clamp(8, 100)
}
