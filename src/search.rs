//! Budgeted rate control. Estimates only choose the next trial. A candidate
//! becomes eligible solely by counting its real, complete encoded bytes.
use crate::metrics::{Phase, span};
use crate::{Encoding, Format, Pixels, Request, check, codecs, score};
use std::sync::atomic::AtomicBool;

pub struct Candidate {
    pub bytes: Vec<u8>,
    pub dims: (u32, u32),
    pub expected_alpha: Option<[u8; 32]>,
    pub format: Format,
    pub encoding: Encoding,
}

impl Candidate {
    pub(crate) fn new(p: &Pixels, format: Format, encoding: Encoding, bytes: Vec<u8>) -> Self {
        Self {
            bytes,
            dims: p.dims(),
            expected_alpha: p.alpha_digest(),
            format,
            encoding,
        }
    }
}

#[derive(Clone, Copy)]
struct Pilot {
    codec: Format,
    scale: f64,
    q: u8,
    first: u8,
}

struct Search<'a> {
    source: &'a Pixels,
    request: Request,
    cancel: &'a AtomicBool,
    graphic: bool,
    max: u32,
    min: u32,
}

/// One encode of the requested grid. Never run rate control or a palette
/// reduction for a plain edit. Reuse and JPEG repacking are handled earlier.
pub(crate) fn without_target(
    image: &Pixels,
    source: Format,
    r: Request,
    lossless: bool,
    cancel: &AtomicBool,
) -> Result<Candidate, String> {
    check(cancel)?;
    let format = r.format.unwrap_or(match source {
        Format::Jpg if image.alpha || lossless => {
            if r.quality.is_some() {
                Format::WebP
            } else {
                Format::Png
            }
        }
        Format::Png if r.quality.is_some() => Format::WebP,
        f => f,
    });
    let white;
    let image = if format == Format::Jpg && image.alpha && r.white {
        white = image.on_white();
        &white
    } else {
        image
    };
    let (setting, bytes) = match format {
        Format::Png => {
            let bytes = codecs::png_full(image, crate::limits::ENCODED_MAX + 1, cancel)?
                .ok_or(crate::limits::OUTPUT_ERROR)?;
            (Encoding::Lossless, bytes)
        }
        Format::Jpg => {
            if lossless {
                return Err(
                    "This JPEG cannot preserve every source pixel. Choose PNG or WebP.".into(),
                );
            }
            let q = r.quality.unwrap_or(95);
            let bytes = codecs::jpeg(image, q, score::graphic(image), true, false, cancel)?;
            (Encoding::Quality(q), bytes)
        }
        Format::WebP => {
            let photo = !image.alpha && !score::graphic(image);
            let q = r.quality.or_else(|| (photo && !lossless).then_some(92));
            let bytes = codecs::webp(image, q, 100, photo, cancel)?;
            (q.map_or(Encoding::Lossless, Encoding::Quality), bytes)
        }
    };
    check(cancel)?;
    Ok(Candidate::new(image, format, setting, bytes))
}

pub fn fit(src: &Pixels, r: Request, edge: u32, cancel: &AtomicBool) -> Result<Candidate, String> {
    debug_assert!(!r.uncapped);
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
        let _time = span(Phase::Resize);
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
            if self.graphic
                && score::artwork(p) == score::Artwork::FewColors
                && let Some(bytes) = codecs::png_exact(p, self.request.ceiling, self.cancel)?
            {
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
    fn palette_quality(&self, p: &Pixels, c: &Candidate) -> Result<(f64, f64), String> {
        let (decoded, _) = Pixels::decode_output(&c.bytes, self.request.ceiling, self.cancel)?;
        let aligned;
        let comparison = if decoded.dims() == p.dims() {
            &decoded
        } else {
            aligned = decoded.resized(p.width, p.height, None)?;
            &aligned
        };
        check(self.cancel)?;
        let error = score::distortion(p, comparison);
        let edge = score::stroke_error(p, comparison);
        check(self.cancel)?;
        Ok((error, edge))
    }

    /// Retain only the compressed bytes between alternatives. When the
    /// palette changes strokes appreciably, compare a measured lossy fit on
    /// the same grid. Reject one-sided comparisons against a reduced preview.
    fn judge_art(&self, p: &Pixels, c: Candidate) -> Result<Candidate, String> {
        let (color, edges) = self.palette_quality(p, &c)?;
        if color < 16. && edges < 0.08 {
            return Ok(c);
        }
        let alternative = self.lossy(Format::WebP, None, None);
        check(self.cancel)?;
        let Ok(other) = alternative else {
            return Ok(c);
        };
        let (other_color, other_edges) = self.palette_quality(p, &other)?;
        let damage = |color: f64, edges: f64| color / 65536. + edges;
        Ok(
            if damage(color, edges) <= damage(other_color, other_edges) {
                c
            } else {
                other
            },
        )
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
            let art = score::artwork(p);
            let sparse = art != score::Artwork::Mixed;
            if r.format.is_none()
                && art == score::Artwork::FewColors
                && let Some(bytes) = codecs::png_exact(p, r.ceiling, self.cancel)?
            {
                return Ok(Candidate::new(p, Format::Png, Encoding::Lossless, bytes));
            }
            if sparse || p.alpha || rate > 0.31 {
                let bytes = if sparse {
                    codecs::webp_art(p, self.cancel)?
                } else {
                    codecs::webp(p, None, 100, false, self.cancel)?
                };
                if self.fits(&bytes) {
                    return Ok(Candidate::new(p, Format::WebP, Encoding::Lossless, bytes));
                }
                if sparse {
                    let size = bytes.len();
                    drop(bytes);
                    if let Some((bytes, n)) = codecs::webp_palette(p, r.ceiling, size, self.cancel)?
                    {
                        return self.judge_art(
                            p,
                            Candidate::new(p, Format::WebP, Encoding::Palette(n), bytes),
                        );
                    }
                }
            }
            if !p.alpha && r.format.is_none() {
                if rate > 0.115
                    && let Some(c) = self.palette(p)?
                {
                    if sparse {
                        return self.judge_art(p, c);
                    }
                    let (error, edges) = self.palette_quality(p, &c)?;
                    if error < 16. && edges < 0.08 {
                        return Ok(c);
                    }
                }
                if rate > 0.175 {
                    return self.lossy(Format::Jpg, None, None);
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
            let _time = span(Phase::Sample);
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
        let rate = r.ceiling as f64 / area as f64;
        if let Some(tiles) = sample.as_ref()
            && !r.keep
            && r.quality.is_none()
            && !self.source.alpha
            && !self.graphic
            && codec == Format::Jpg
            && (0.019..0.04).contains(&rate)
        {
            let selection = self.compare_photos(tiles)?;
            return self.lossy(selection.codec, None, Some(selection));
        }
        self.lossy(codec, sample.as_ref(), None)
    }
    fn encode(&self, p: &Pixels, codec: Format, q: u8) -> Result<Vec<u8>, String> {
        check(self.cancel)?;
        match codec {
            Format::WebP => codecs::webp(p, Some(q), 100, !self.graphic, self.cancel),
            Format::Jpg => {
                let (w, h) = self.source.aspect(self.max);
                let full_color = self.request.ceiling * 3 >= w as usize * h as usize;
                codecs::jpeg(
                    p,
                    q,
                    self.graphic,
                    full_color,
                    full_color && w * h <= 1_000_000,
                    self.cancel,
                )
            }
            Format::Png => unreachable!(),
        }
    }
    fn predicted_bytes(&self, sample: &Pixels, codec: Format, q: u8) -> Result<usize, String> {
        let _time = span(Phase::Sample);
        let bytes = self.encode(sample, codec, q)?.len();
        let overhead = if codec == Format::WebP { 120 } else { 500 };
        let scale = self.source.data.len() as f64 / sample.data.len() as f64;
        Ok((bytes.saturating_sub(overhead) as f64 * scale) as usize + overhead)
    }

    /// Compare actual miniature encodes on a matched grid. The JPEG pilots
    /// explore different amounts of resampling. Only consider a full-resolution
    /// WebP when JPEG would need to shrink and the projected rates are close.
    fn compare_photos(&self, tiles: &Pixels) -> Result<Pilot, String> {
        let pilot = |q: u8| -> Result<Pilot, String> {
            let n = self.predicted_bytes(tiles, Format::Jpg, q)?;
            let ratio = self.ratio(n);
            let scale = ratio.powf(0.64).min(1.);
            let first = if ratio >= 1.0 {
                guess(q, ratio, Format::Jpg)
            } else {
                q
            };
            Ok(Pilot {
                codec: Format::Jpg,
                scale,
                q,
                first,
            })
        };
        let base = pilot(54)?;
        if !(0.46..0.98).contains(&base.scale) {
            return Ok(base);
        }
        let second = pilot(60)?;
        let trial = |p: Pilot| -> Result<(f64, f64), String> {
            let w = (tiles.width as f64 * p.scale).round().max(1.) as u32;
            let h = (tiles.height as f64 * p.scale).round().max(1.) as u32;
            let (decoded, estimated) = {
                let _time = span(Phase::Sample);
                let resized;
                let tile = if p.scale < 1. {
                    let mut temp = tiles.resized(w, h, None)?;
                    score::sharpen(&mut temp);
                    resized = temp;
                    &resized
                } else {
                    tiles
                };
                let bytes = self.encode(tile, p.codec, p.first)?;
                let header = if p.codec == Format::Jpg { 500 } else { 120 };
                let estimate = bytes.len().saturating_sub(header) as f64
                    * self.source.data.len() as f64
                    / tiles.data.len() as f64
                    + header as f64;
                (
                    Pixels::decode(&bytes)?.0,
                    estimate / self.request.ceiling as f64,
                )
            };
            let error = score::matched(tiles, &decoded)?;
            Ok((error, estimated))
        };
        let (base_error, base_size) = trial(base)?;
        let (second_error, second_size) = trial(second)?;
        // Account for the extra quantization an oversized pilot would need.
        let penalty = |n: f64| 1. + (n - 1.).clamp(0., 0.5) * 0.15;
        let a = base_error * penalty(base_size);
        let b = second_error * penalty(second_size);
        let mut chosen = if b <= a * 1.025 && second.scale >= 0.82 * base.scale {
            second
        } else {
            base
        };
        // The seams between independently sampled tiles amplify coding cost.
        // Calibrate the first guess for that bias, then use real byte counts.
        let estimate = if chosen.q == base.q {
            base_size
        } else {
            second_size
        };
        chosen.first = guess(chosen.q, (1.30 / estimate).clamp(0.86, 1.16), Format::Jpg);
        if self.request.format.is_none() && base.scale >= 0.70 {
            let webp = Pilot {
                codec: Format::WebP,
                scale: 1.0,
                first: 70,
                q: 70,
            };
            let (err, rate) = trial(webp)?;
            if (0.83..=1.12).contains(&rate) && err * penalty(rate) < a.min(b) * 0.96 {
                chosen = webp;
            }
        }
        Ok(chosen)
    }
    fn lossy(
        &self,
        codec: Format,
        sample: Option<&Pixels>,
        pilot: Option<Pilot>,
    ) -> Result<Candidate, String> {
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
        let ideal = pilot.map_or(ideal, |p| p.q);
        let mut edge = self.max;
        let mut first = ideal;
        if let Some(p) = pilot {
            edge = ((self.max as f64 * p.scale).round() as u32).clamp(self.min, self.max);
            first = p.first;
        }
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
                // Low-complexity photos often land just above the WebP budget.
                // On denser photos keep Q stable until we bracket the scale.
                if fixed.is_none() && codec == Format::WebP && rate / ratio < 0.040 {
                    first = if rate < 0.009 {
                        ideal.saturating_sub(2)
                    } else {
                        ideal.saturating_sub(1)
                    };
                }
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
        q: u8,
        bytes: Vec<u8>,
    ) -> Result<Option<Candidate>, String> {
        let mut best = refine(self.request, self.graphic, p.dims(), f, q, bytes, |q| {
            self.encode(p, f, q)
        })?;
        if let Some(candidate) = &mut best {
            candidate.expected_alpha = p.alpha_digest();
        }
        Ok(best)
    }
}

/// When a large 4:2:0 photo will stay full size, all Q trials can work
/// directly on one set of chroma-subsampled planes. The caller drops the RGB
/// allocation first. Otherwise continue through the regular scale search.
pub(crate) struct FullJpeg {
    planes: codecs::Planar,
    dims: (u32, u32),
    first: u8,
}
pub(crate) fn full_jpeg(
    src: &Pixels,
    r: Request,
    cancel: &AtomicBool,
) -> Result<Option<FullJpeg>, String> {
    let area = src.width as usize * src.height as usize;
    if area <= 2_500_000
        || src.alpha
        || r.ceiling * 3 >= area
        || r.format.is_some_and(|f| f != Format::Jpg)
        || r.quality.is_some() && r.format.is_none()
        || r.ceiling * 25 < area && !r.keep
        || score::graphic(src)
    {
        return Ok(None);
    }
    let s = Search {
        source: src,
        request: r,
        cancel,
        graphic: false,
        max: src.edge(),
        min: src.edge(),
    };
    let sample = {
        let _time = span(Phase::Sample);
        score::mosaic(src)
    };
    let ideal = r
        .quality
        .unwrap_or(if r.ceiling * 1000 < area * 19 { 58 } else { 54 });
    let n = s.predicted_bytes(&sample, Format::Jpg, ideal)?;
    let ratio = s.ratio(n);
    if (!r.keep || r.format.is_none()) && ratio < 1.0 {
        return Ok(None);
    }
    let first = if r.quality.is_some() || ratio < 1.0 {
        ideal
    } else {
        guess(ideal, ratio, Format::Jpg)
    };
    let _time = span(Phase::Sample);
    let planes = codecs::Planar::new(src, cancel)?;
    Ok(Some(FullJpeg {
        planes,
        dims: src.dims(),
        first,
    }))
}
impl FullJpeg {
    pub(crate) fn finish(
        self,
        r: Request,
        cancel: &AtomicBool,
    ) -> Result<Option<Candidate>, String> {
        let bytes = self.planes.encode(self.first, cancel)?;
        let ratio = (r.ceiling - 1) as f64 / bytes.len().max(1) as f64;
        if r.quality.is_some() {
            return Ok((bytes.len() < r.ceiling).then_some(Candidate {
                dims: self.dims,
                expected_alpha: None,
                format: Format::Jpg,
                encoding: Encoding::Quality(self.first),
                bytes,
            }));
        }
        // An optimistic sample can be wrong on a crowded or noisy edge.
        // Retry using the normal resize path instead of forcing very low Q.
        if ratio < 0.8 && !r.keep && self.first <= 54 {
            return Ok(None);
        }
        refine(r, false, self.dims, Format::Jpg, self.first, bytes, |q| {
            self.planes.encode(q, cancel)
        })
    }
}
fn refine(
    request: Request,
    graphic: bool,
    dims: (u32, u32),
    f: Format,
    mut q: u8,
    mut bytes: Vec<u8>,
    encode: impl Fn(u8) -> Result<Vec<u8>, String>,
) -> Result<Option<Candidate>, String> {
    let floor = if request.keep {
        8
    } else if graphic {
        24
    } else {
        18
    };
    let mut lo = 0;
    let mut hi = 101;
    let mut best = None;
    let mut previous: Option<(u8, f64)> = None;
    const MAX_TRIALS: usize = 10;
    for trial in 1..=MAX_TRIALS {
        let ratio = (request.ceiling - 1) as f64 / bytes.len().max(1) as f64;
        if !bytes.is_empty() && bytes.len() < request.ceiling {
            lo = q;
            best = Some(Candidate {
                dims,
                expected_alpha: None,
                format: f,
                encoding: Encoding::Quality(q),
                bytes,
            });
            let near = if f == Format::WebP && !graphic && !request.keep && q >= 76 {
                1.047
            } else {
                1.012
            };
            if ratio < near || lo == 100 {
                break;
            }
        } else {
            hi = q;
            if q <= floor {
                break;
            }
        }
        if hi <= lo + 1 || trial == MAX_TRIALS {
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
        bytes = encode(q)?;
    }
    Ok(best)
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

#[test]
fn every_refinement_encode_is_evaluated() {
    use std::cell::Cell;
    let trials = Cell::new(1);
    let best = refine(
        Request {
            ceiling: 1001,
            ..Default::default()
        },
        false,
        (16, 16),
        Format::Jpg,
        20,
        vec![0; 980],
        |q| {
            trials.set(trials.get() + 1);
            Ok(vec![q; 980])
        },
    )
    .unwrap()
    .unwrap();
    assert_eq!(trials.get(), 10);
    assert_eq!(best.encoding, Encoding::Quality(29));
    assert_eq!(best.bytes[0], 29);
}
