//! Local, cancellable still-image compression. The UI and evaluator share this code.
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

mod codecs;
mod geometry;
mod input;
#[cfg(not(imagein_store))]
pub mod integration;
pub mod jobs;
mod jpeg;
mod limits;
pub mod metrics;
mod pixels;
mod preview;
mod score;
mod search;
mod store;
mod thumbnail;
pub use geometry::{Exact, Geometry, Padding, Recipe, Region};
pub use input::{Header, Source};
pub use limits::{Request, Unit, display_limit, filename_limit, parse_limit};
use metrics::{Phase, span};
pub use pixels::{Crop, Pixels};
pub use preview::{Prepared, Preview};
pub use store::{ReplaceConsent, SaveIntent, Saved, ensure_original};
pub use thumbnail::{Thumbnail, ThumbnailPath};

#[cfg(test)]
mod tests;
#[cfg(test)]
fn test_dir(name: &str) -> PathBuf {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let base = std::path::absolute("target/fixtures").unwrap();
    std::fs::create_dir_all(&base).unwrap();
    loop {
        let path = base.join(format!(
            "{name}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        match std::fs::create_dir(&path) {
            Ok(()) => return path,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => panic!("{e}"),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Format {
    Jpg,
    Png,
    WebP,
}
impl Format {
    pub fn name(self) -> &'static str {
        match self {
            Self::Jpg => "JPG",
            Self::Png => "PNG",
            Self::WebP => "WebP",
        }
    }
    pub fn ext(self) -> &'static str {
        match self {
            Self::Jpg => "jpg",
            Self::Png => "png",
            Self::WebP => "webp",
        }
    }
    pub fn image(self) -> image::ImageFormat {
        match self {
            Self::Jpg => image::ImageFormat::Jpeg,
            Self::Png => image::ImageFormat::Png,
            Self::WebP => image::ImageFormat::WebP,
        }
    }
    pub fn matches(self, path: &Path) -> bool {
        path.extension().and_then(|x| x.to_str()).is_some_and(|e| {
            e.eq_ignore_ascii_case(self.ext())
                || self == Self::Jpg && e.eq_ignore_ascii_case("jpeg")
        })
    }
}
pub struct Photo<P = Pixels> {
    pub header: Header,
    pub path: PathBuf,
    pub pixels: Arc<P>,
    pub size: usize,
    pub format: Format,
    hash: [u8; 32],
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    Original,
    Repacked,
    Reencoded,
    Lossless,
    NearLossless(u8),
    Palette(u16),
    Quality(u8),
}

pub struct Proof<P = Pixels> {
    pub recipe: Recipe,
    // Bind the public report to what was verified, including geometry and cap.
    verified_recipe: Recipe,
    pub changes: Changes,
    pixel_hash: [u8; 32],
    pub pixels: Arc<P>,
    bytes: Arc<Vec<u8>>,
    pub original: bool,
    pub format: Format,
    pub encoding: Encoding,
    pub request: Request,
    pub size: usize,
    input_hash: [u8; 32],
    input_path: PathBuf,
}
/// Explicit facts about the part of an image that an encoder did not retain.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Changes {
    pub resized: bool,
    pub selected_crop: bool,
    pub padded: bool,
    pub flattened: bool,
    pub metadata_removed: bool,
    pub profile_removed: bool,
    pub reduced_depth: bool,
}

impl<P> Proof<P> {
    /// Show a warning, especially before confirming a replacement. A valid
    /// larger upload can be verified but cannot be reopened as a new source.
    pub fn exceeds_input_limit(&self) -> bool {
        self.bytes.len() > limits::INPUT_MAX
    }
    pub fn decoded_digest(&self) -> [u8; 32] {
        self.pixel_hash
    }
    pub fn original_digest(&self) -> [u8; 32] {
        self.input_hash
    }
    pub fn bytes(&self) -> Option<&[u8]> {
        (!self.original).then_some(&self.bytes)
    }
    pub fn setting(&self) -> String {
        match self.encoding {
            Encoding::Original => "Original".into(),
            Encoding::Repacked => "Same pixels".into(),
            Encoding::Reencoded => "Re-encoded".into(),
            Encoding::NearLossless(q) => format!("Near-lossless {q}"),
            Encoding::Palette(n) => format!("{n} colors"),
            Encoding::Quality(q) => format!("Q{q}"),
            Encoding::Lossless => "Lossless".into(),
        }
    }
}

pub(crate) fn check(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        Err("Cancelled".into())
    } else {
        Ok(())
    }
}
impl<P> Photo<P> {
    pub fn unchanged(&self) -> bool {
        store::unchanged(&self.path, self.size, self.hash)
    }
    pub fn identity(&self) -> Source {
        Source {
            path: self.path.clone(),
            header: self.header,
            size: self.size,
            hash: self.hash,
        }
    }
}
impl Photo {
    pub fn open(path: &Path) -> Result<Self, String> {
        let path = std::path::absolute(path).map_err(|_| "Check the file path.")?;
        let (input, data) = {
            let _time = span(Phase::Open);
            let data = store::read_input(&path)?;
            (Source::from_data(&path, &data)?, data)
        };
        input.decode_bytes(&data, &AtomicBool::new(false))
    }
    pub fn fit(&self, request: Request, cancel: &AtomicBool) -> Result<Proof, String> {
        self.fit_with(request.into(), cancel)
    }
    pub fn fit_with(&self, recipe: Recipe, cancel: &AtomicBool) -> Result<Proof, String> {
        check(cancel)?;
        let request = recipe.request;
        let src = &*self.pixels;
        let plan = recipe.plan(src.width, src.height)?;
        let (w, h) = plan.bounds;
        let same_format = request.format.is_none_or(|f| f == self.format);
        if !request.fresh
            && !plan.edited
            && request.quality.is_none()
            && same_format
            && self.format.matches(&self.path)
            && request.accepts(self.size)
            && src.dims() == (w, h)
        {
            let pixel_hash = src.digest();
            check(cancel)?;
            return Ok(Proof {
                pixels: self.pixels.clone(),
                bytes: Arc::new(Vec::new()),
                size: self.size,
                pixel_hash,
                original: true,
                format: self.format,
                encoding: Encoding::Original,
                recipe,
                verified_recipe: recipe,
                request,
                changes: Changes::default(),
                input_hash: self.hash,
                input_path: self.path.clone(),
            });
        }
        if recipe.lossless && self.header.high_depth {
            return Err("An 8-bit export cannot preserve the original bit depth. Keep the original or allow conversion.".into());
        }
        let flatten = request.format == Some(Format::Jpg) && plan.includes_transparency(src);
        if flatten && !request.white {
            return Err("JPEG needs a solid background. Choose white or keep transparency with PNG or WebP.".into());
        }
        if recipe.lossless && flatten {
            return Err("Flattening would change transparent pixels. Choose PNG or WebP.".into());
        }
        let transformed = plan.apply(src)?;
        check(cancel)?;
        let image = transformed.as_ref().unwrap_or(src);
        let r = Request {
            keep: plan.fixed,
            ..request
        };
        let result = self.choose(image, recipe, r, plan, cancel)?;
        self.identity()
            .finish(recipe, plan, result, Some(image), flatten, cancel)
    }
    fn choose(
        &self,
        image: &Pixels,
        recipe: Recipe,
        r: Request,
        plan: geometry::Plan,
        cancel: &AtomicBool,
    ) -> Result<search::Candidate, String> {
        let same_size = !plan.edited && plan.bounds == image.dims();
        let natural = r.quality.is_none();
        let candidate =
            |format, encoding, bytes| search::Candidate::new(image, format, encoding, bytes);
        let near = r
            .byte_target()
            .is_some_and(|cap| self.size >= cap && self.size - cap <= self.size / 5);
        if same_size
            && self.format == Format::Jpg
            && r.format.is_none_or(|f| f == Format::Jpg)
            && natural
            && (recipe.lossless || near || r.uncapped)
        {
            let bytes = self.identity().read(cancel)?;
            if let Some(smaller) = jpeg::repack(
                &bytes,
                self.header.orientation,
                r.byte_target().unwrap_or(limits::ENCODED_MAX + 1),
                cancel,
            ) {
                return Ok(candidate(Format::Jpg, Encoding::Repacked, smaller));
            }
            check(cancel)?;
        }
        if recipe.lossless && self.header.profile {
            return Err("The color profile cannot be preserved in this conversion. Keep the original or allow conversion.".into());
        }
        if r.uncapped {
            return search::without_target(image, self.format, r, recipe.lossless, cancel);
        }
        if recipe.lossless
            || (near
                && same_size
                && self.format == Format::Png
                && r.format.is_none()
                && natural
                && !self.header.high_depth
                && !self.header.profile)
        {
            if r.format.is_none_or(|f| f == Format::Png)
                && let Some(bytes) = codecs::png_full(image, r.ceiling, cancel)?
            {
                return Ok(candidate(Format::Png, Encoding::Lossless, bytes));
            }
            let art = score::artwork(image);
            if art == score::Artwork::FewColors
                && r.format.is_none_or(|f| f == Format::Png)
                && let Some(bytes) = codecs::png_exact(image, r.ceiling, cancel)?
            {
                return Ok(candidate(Format::Png, Encoding::Lossless, bytes));
            }
            if recipe.lossless && r.format.is_none_or(|f| f == Format::WebP) {
                let bytes = if art != score::Artwork::Mixed {
                    codecs::webp_art(image, cancel)?
                } else {
                    codecs::webp(image, None, 100, false, cancel)?
                };
                if bytes.len() < r.ceiling {
                    return Ok(candidate(Format::WebP, Encoding::Lossless, bytes));
                }
            }
            if recipe.lossless {
                return Err("All original pixels cannot be kept at this limit and format.".into());
            }
        }
        search::fit(image, r, plan.bounds.0.max(plan.bounds.1), cancel)
    }
}
impl Source {
    fn finish(
        &self,
        recipe: Recipe,
        plan: geometry::Plan,
        result: search::Candidate,
        image: Option<&Pixels>,
        flattened: bool,
        cancel: &AtomicBool,
    ) -> Result<Proof, String> {
        let request = recipe.request;
        let (w, h) = plan.bounds;
        check(cancel)?;
        if result.bytes.len() > limits::ENCODED_MAX {
            return Err(limits::OUTPUT_ERROR.into());
        }
        if !request.accepts(result.bytes.len()) {
            return Err("Output did not pass the size check.".into());
        }
        let _time = span(Phase::Proof);
        let (decoded, format) =
            Pixels::decode_output(&result.bytes, request.byte_target(), cancel)?;
        if format != result.format
            || request.format.is_some_and(|f| f != format)
            || decoded.dims() != result.dims
            || decoded.width > w
            || decoded.height > h
            || (plan.fixed && decoded.dims() != (w, h))
        {
            return Err("The copy did not pass verification.".into());
        }
        if result.expected_alpha != decoded.alpha_digest() {
            return Err("Transparency changed. No copy was made.".into());
        }
        let changes = Changes {
            resized: (self.header.width, self.header.height) != decoded.dims(),
            selected_crop: recipe.geometry.crop.is_some(),
            padded: plan.has_padding(),
            flattened,
            metadata_removed: true,
            profile_removed: self.header.profile && result.encoding != Encoding::Repacked,
            reduced_depth: self.header.high_depth,
        };
        let unchanged = matches!(result.encoding, Encoding::Lossless | Encoding::Repacked)
            && !changes.profile_removed
            && !changes.reduced_depth
            && !plan.edited
            && image.is_some_and(|p| p == &decoded);
        if (recipe.lossless || result.encoding == Encoding::Repacked) && !unchanged {
            return Err("Could not preserve every source pixel. No copy was made.".into());
        }
        let encoding = if !unchanged && result.encoding == Encoding::Lossless {
            Encoding::Reencoded
        } else {
            result.encoding
        };
        let pixel_hash = decoded.digest();
        check(cancel)?;
        Ok(Proof {
            pixels: Arc::new(decoded),
            size: result.bytes.len(),
            bytes: Arc::new(result.bytes),
            original: false,
            format,
            encoding,
            recipe,
            verified_recipe: recipe,
            request,
            changes,
            pixel_hash,
            input_hash: self.hash,
            input_path: self.path.clone(),
        })
    }
}
