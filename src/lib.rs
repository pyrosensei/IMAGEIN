//! Local, cancellable still-image compression. The UI and evaluator share this code.
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

mod codecs;
pub mod integration;
pub mod jobs;
mod limits;
mod pixels;
mod score;
mod search;
mod store;
pub use limits::{Request, Unit, display_limit, filename_limit, parse_limit};
pub use pixels::{Crop, Pixels};
pub use store::ensure_original;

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
pub struct Photo {
    pub path: PathBuf,
    pub pixels: Arc<Pixels>,
    pub size: usize,
    pub format: Format,
    hash: [u8; 32],
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    Original,
    Lossless,
    NearLossless(u8),
    Palette(u16),
    Quality(u8),
}

pub struct Proof {
    pub pixels: Arc<Pixels>,
    bytes: Vec<u8>,
    pub original: bool,
    pub format: Format,
    pub encoding: Encoding,
    pub request: Request,
    pub size: usize,
    input_hash: [u8; 32],
    input_path: PathBuf,
}
impl Proof {
    pub fn bytes(&self) -> Option<&[u8]> {
        (!self.original).then_some(&self.bytes)
    }
    pub fn setting(&self) -> String {
        match self.encoding {
            Encoding::Original => "Original".into(),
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
impl Photo {
    pub fn open(path: &Path) -> Result<Self, String> {
        let data = store::read_input(path)?;
        let size = data.len();
        let hash = Sha256::digest(&data).into();
        let (pixels, format) = Pixels::decode(&data)?;
        Ok(Self {
            path: path.to_path_buf(),
            size,
            hash,
            format,
            pixels: Arc::new(pixels),
        })
    }
    pub fn unchanged(&self) -> bool {
        store::read_input(&self.path).is_ok_and(|data| {
            data.len() == self.size && <[u8; 32]>::from(Sha256::digest(&data)) == self.hash
        })
    }
    pub fn fit(&self, request: Request, cancel: &AtomicBool) -> Result<Proof, String> {
        check(cancel)?;
        let src = &self.pixels;
        let (w, h) = request.bounds(src.width, src.height)?;
        if !request.fresh
            && request.quality.is_none()
            && request.format.is_none_or(|f| f == self.format)
            && self.format.matches(&self.path)
            && self.size < request.ceiling
            && src.dims() == (w, h)
        {
            return Ok(Proof {
                pixels: self.pixels.clone(),
                bytes: Vec::new(),
                size: self.size,
                original: true,
                format: self.format,
                encoding: Encoding::Original,
                request,
                input_hash: self.hash,
                input_path: self.path.clone(),
            });
        }
        if request.format == Some(Format::Jpg) && src.alpha && !request.white {
            return Err("JPEG needs a solid background. Choose white or keep transparency with PNG or WebP.".into());
        }
        let result = search::fit(src, request, w.max(h), cancel)?;
        check(cancel)?;
        if result.bytes.len() >= request.ceiling || result.bytes.is_empty() {
            return Err("Output did not pass the size check.".into());
        }
        let (decoded, format) = Pixels::decode(&result.bytes)?;
        if format != result.format
            || decoded.dims() != result.dims
            || decoded.width > w
            || decoded.height > h
            || (request.keep && decoded.dims() != src.dims())
        {
            return Err("The copy did not pass verification.".into());
        }
        if src.alpha
            && format != Format::Jpg
            && src.dims() == decoded.dims()
            && (!decoded.alpha
                || !src
                    .data
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(decoded.data.as_chunks::<4>().0)
                    .all(|(a, b)| a[3] == b[3]))
        {
            return Err("Transparency changed. No copy was made.".into());
        }
        check(cancel)?;
        Ok(Proof {
            pixels: Arc::new(decoded),
            size: result.bytes.len(),
            bytes: result.bytes,
            original: false,
            format,
            encoding: result.encoding,
            request,
            input_hash: self.hash,
            input_path: self.path.clone(),
        })
    }
}
