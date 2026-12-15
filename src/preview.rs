//! Short-lived decode jobs. A resting session owns two small surfaces and a
//! single copy of the encoded proof. Native detail is decoded on demand.
use crate::{
    Photo, Pixels, Proof, Recipe, Source, check,
    metrics::{self, Phase, span},
};
use std::{
    ops::Deref,
    sync::{Arc, atomic::AtomicBool},
};

const THUMB_EDGE: u32 = 384;
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Detail {
    Original(Source),
    Output(Arc<Vec<u8>>),
}
impl Detail {
    pub(crate) fn decode(&self) -> Result<Pixels, String> {
        match self {
            Self::Original(input) => {
                let bytes = input.read(&AtomicBool::new(false))?;
                Ok(Pixels::decode(&bytes)?.0)
            }
            Self::Output(bytes) => Ok(Pixels::decode_output(
                bytes,
                crate::limits::OUTPUT_CEILING_MAX,
                &AtomicBool::new(false),
            )?
            .0),
        }
    }
}
pub struct Preview {
    /// The upright dimensions of the picture. The stored thumbnail is smaller.
    pub width: u32,
    pub height: u32,
    pub alpha: bool,
    thumbnail: Pixels,
}
impl Deref for Preview {
    type Target = Pixels;
    fn deref(&self) -> &Pixels {
        &self.thumbnail
    }
}
impl Preview {
    pub fn dims(&self) -> (u32, u32) {
        (self.width, self.height)
    }
    pub fn thumbnail(&self) -> &Pixels {
        &self.thumbnail
    }
    pub fn retained_pixel_bytes(&self) -> usize {
        self.thumbnail.data.capacity()
    }
    fn new(src: &Pixels, detail: Detail) -> Result<Self, String> {
        let _time = span(Phase::Preview);
        let mut thumbnail = src.thumb(THUMB_EDGE)?;
        if thumbnail.dims() != src.dims() {
            thumbnail.detail = Some(detail)
        }
        Ok(Self {
            width: src.width,
            height: src.height,
            alpha: src.alpha,
            thumbnail,
        })
    }
}
pub struct Prepared {
    pub photo: Arc<Photo<Preview>>,
    pub proof: Arc<Proof<Preview>>,
}

impl Photo {
    pub(crate) fn preview(&self) -> Result<Arc<Photo<Preview>>, String> {
        let pixels = Preview::new(&self.pixels, Detail::Original(self.identity()))?;
        Ok(Arc::new(Photo {
            path: self.path.clone(),
            size: self.size,
            hash: self.hash,
            header: self.header,
            format: self.format,
            pixels: Arc::new(pixels),
        }))
    }
}
impl Proof {
    fn compact(self, original: &Photo<Preview>) -> Result<Proof<Preview>, String> {
        let preview = if self.original {
            original.pixels.clone()
        } else {
            Arc::new(Preview::new(
                &self.pixels,
                Detail::Output(self.bytes.clone()),
            )?)
        };
        metrics::release(self.pixels);
        Ok(Proof {
            pixels: preview,
            bytes: self.bytes,
            format: self.format,
            recipe: self.recipe,
            verified_recipe: self.verified_recipe,
            changes: self.changes,
            pixel_hash: self.pixel_hash,
            original: self.original,
            encoding: self.encoding,
            request: self.request,
            size: self.size,
            input_hash: self.input_hash,
            input_path: self.input_path,
        })
    }
}
impl Source {
    /// Optional low-resolution inspection before an export request settles.
    /// Header and thumbnail never authorize reuse or saving.
    pub fn thumbnail(&self, edge: u32, cancel: &AtomicBool) -> Result<crate::Thumbnail, String> {
        if !(1..=1024).contains(&edge) {
            return Err("Use a thumbnail edge from 1 to 1024 pixels.".into());
        }
        let _time = span(Phase::Preview);
        let mut bytes = self.read(cancel)?;
        if let Some(thumbnail) = crate::thumbnail::quick(&mut bytes, self.header, edge, cancel)? {
            return Ok(thumbnail);
        }
        let full = self.decode_bytes(&bytes, cancel)?;
        check(cancel)?;
        Ok(crate::Thumbnail {
            pixels: full.pixels.thumb(edge)?,
            method: crate::ThumbnailPath::FullDecode,
            decoder_size: full.pixels.dims(),
        })
    }
    pub fn preview(&self, cancel: &AtomicBool) -> Result<Arc<Photo<Preview>>, String> {
        let mut small = self.thumbnail(THUMB_EDGE, cancel)?.pixels;
        let (width, height) = (self.header.width, self.header.height);
        if small.dims() != (width, height) {
            small.detail = Some(Detail::Original(self.clone()))
        }
        let preview = Preview {
            width,
            height,
            alpha: small.alpha,
            thumbnail: small,
        };
        Ok(Arc::new(Photo {
            path: self.path.clone(),
            size: self.size,
            hash: self.hash,
            header: self.header,
            format: self.header.format,
            pixels: Arc::new(preview),
        }))
    }
    pub fn prepare(&self, recipe: Recipe, cancel: &AtomicBool) -> Result<Prepared, String> {
        self.prepare_cached(recipe, cancel, &mut None)
    }
    pub(crate) fn prepare_cached(
        &self,
        recipe: Recipe,
        cancel: &AtomicBool,
        cache: &mut Option<Arc<Photo<Preview>>>,
    ) -> Result<Prepared, String> {
        check(cancel)?;
        let input = self.decode(cancel)?;
        let photo = match cache {
            Some(existing) if existing.identity() == *self => existing.clone(),
            _ => {
                let p = input.preview()?;
                *cache = Some(p.clone());
                p
            }
        };
        check(cancel)?;
        let plan = recipe.plan(self.header.width, self.header.height)?;
        let request = recipe.request;
        let allow_full = !plan.edited
            && !recipe.lossless
            && input.pixels.dims() == plan.bounds
            && self.size >= request.ceiling
            && self.size - request.ceiling > self.size / 5;
        let proof = if allow_full
            && let Some(full) = crate::search::full_jpeg(&input.pixels, request, cancel)?
        {
            metrics::release(input);
            if let Some(result) = full.finish(request, cancel)? {
                self.finish(recipe, plan, result, None, false, cancel)?
            } else {
                let retry = self.decode(cancel)?;
                retry.fit_with(recipe, cancel)?
            }
        } else {
            let proof = input.fit_with(recipe, cancel);
            metrics::release(input);
            proof?
        };
        let proof = Arc::new(proof.compact(&photo)?);
        check(cancel)?;
        Ok(Prepared { photo, proof })
    }
}
