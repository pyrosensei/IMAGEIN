//! Geometry is expressed in upright source coordinates. A crop is always
//! selected by the caller. An exact canvas either matches that aspect ratio
//! or needs an explicit padding color. No center crop or stretching.
use crate::{
    Pixels, Request,
    metrics::{Phase, span},
};
#[cfg(test)]
mod tests;
use fast_image_resize::{
    Resizer,
    images::{TypedCroppedImage, TypedImage, TypedImageRef},
    pixels::{U8x3, U8x4},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Region {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}
impl Region {
    pub fn check(self, width: u32, height: u32) -> Result<(), String> {
        if self.width == 0
            || self.height == 0
            || self.x.checked_add(self.width).is_none_or(|v| v > width)
            || self.y.checked_add(self.height).is_none_or(|v| v > height)
        {
            return Err("Select a positive rectangle inside the upright picture.".into());
        }
        Ok(())
    }
    fn render(self, src: &Pixels, w: u32, h: u32) -> Result<Pixels, String> {
        if (self.width, self.height) == src.dims() {
            return src.resized(w, h, None);
        }
        // A fractional crop box moves the filter centers, but Lanczos taps
        // can still reach pixels outside that box. Restrict the image view
        // first, so the kernel sees only the explicitly selected rectangle.
        let mut data = vec![0; w as usize * h as usize * src.channels()];
        let error = "Could not resize this selection.";
        macro_rules! render {
            ($pixel:ty) => {{
                let source = TypedImageRef::<$pixel>::from_buffer(src.width, src.height, &src.data)
                    .map_err(|_| error)?;
                let view = TypedCroppedImage::new(source, self.x, self.y, self.width, self.height)
                    .map_err(|_| error)?;
                let mut dest =
                    TypedImage::<$pixel>::from_buffer(w, h, &mut data).map_err(|_| error)?;
                Resizer::new()
                    .resize_typed(&view, &mut dest, None)
                    .map_err(|_| error)?;
            }};
        }
        if src.alpha {
            render!(U8x4)
        } else {
            render!(U8x3)
        }
        Ok(Pixels::packed(w, h, src.alpha, data))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Padding {
    Transparent,
    Solid([u8; 3]),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Exact {
    pub width: u32,
    pub height: u32,
    pub padding: Option<Padding>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Geometry {
    pub crop: Option<Region>,
    pub exact: Option<Exact>,
}

/// `lossless` requires the same upright source samples, including alpha.
/// It rejects edits and any inherently lossy bit-depth conversion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Recipe {
    pub request: Request,
    pub geometry: Geometry,
    pub lossless: bool,
}
impl From<Request> for Recipe {
    fn from(request: Request) -> Self {
        Self {
            request,
            ..Self::default()
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Plan {
    selected: Region,
    pub bounds: (u32, u32),
    content: (u32, u32),
    padding: Option<Padding>,
    pub fixed: bool,
    pub edited: bool,
}
impl Recipe {
    pub(crate) fn plan(self, w: u32, h: u32) -> Result<Plan, String> {
        let r = self.request;
        let g = self.geometry;
        let full = Region {
            x: 0,
            y: 0,
            width: w,
            height: h,
        };
        let selected = g.crop.unwrap_or(full);
        selected.check(w, h)?;
        let (sw, sh) = (selected.width, selected.height);
        let fit = r.bounds(sw, sh)?;
        let mut plan = Plan {
            selected,
            bounds: fit,
            content: (sw, sh),
            padding: None,
            fixed: r.keep,
            edited: selected != full,
        };
        if let Some(ex) = g.exact {
            let (x, y) = (ex.width, ex.height);
            if x == 0 || y == 0 || x.max(y) > 8192 || u64::from(x) * u64::from(y) > 32_000_000 {
                return Err("Use exact dimensions up to 8,192 per side and 32 MP total.".into());
            }
            if r.max_width.is_some_and(|v| v < x) || r.max_height.is_some_and(|v| v < y) {
                return Err("Exact dimensions exceed the pixel bounds.".into());
            }
            let content = Request {
                max_width: Some(x),
                max_height: Some(y),
                keep: false,
                ..r
            }
            .bounds(sw, sh)?;
            if ex.padding.is_none() && content != (x, y) {
                return Err("Select a crop matching the exact size, or use padding. IMAGEIN will not stretch or enlarge the picture.".into());
            }
            plan.content = content;
            plan.padding = ex.padding;
            plan.bounds = (x, y);
            plan.fixed = true;
            plan.edited |= (x, y) != (sw, sh) || content != (sw, sh);
        }
        if r.keep && plan.edited {
            return Err("The selected geometry conflicts with Keep original dimensions.".into());
        }
        if self.lossless && (r.quality.is_some() || plan.edited || plan.bounds != (w, h)) {
            return Err("Preserving all pixels requires the original dimensions and no crop or quality setting.".into());
        }
        // A geometry-only export must render the final grid here. The
        // budgeted search normally performs the final fit-within reduction.
        if r.uncapped && g.exact.is_none() && fit != (sw, sh) {
            plan.content = fit;
            plan.edited = true;
        }
        plan.fixed |= self.lossless || r.uncapped;
        Ok(plan)
    }
}
impl Plan {
    pub(crate) fn has_padding(self) -> bool {
        self.padding.is_some() && self.bounds != self.content
    }
    /// Decide consent in upright input coordinates. With a large reduction
    /// a single partially transparent sample can round to opaque.
    pub(crate) fn includes_transparency(self, src: &Pixels) -> bool {
        if self.has_padding() && self.padding == Some(Padding::Transparent) {
            return true;
        }
        if !src.alpha {
            return false;
        }
        let rect = self.selected;
        if (rect.width, rect.height) == src.dims() {
            // Decode already removed all-opaque alpha planes.
            return true;
        }
        let rgba = src.data.as_chunks::<4>().0;
        (rect.y..rect.y + rect.height).any(|y| {
            let first = (y * src.width + rect.x) as usize;
            rgba[first..first + rect.width as usize]
                .iter()
                .any(|p| p[3] != 255)
        })
    }
    pub fn apply(self, src: &Pixels) -> Result<Option<Pixels>, String> {
        if !self.edited {
            return Ok(None);
        }
        let _time = span(Phase::Resize);
        let (w, h) = self.content;
        let mut image = self.selected.render(src, w, h)?;
        image.compact_alpha();
        if self.content == self.bounds || self.padding.is_none() {
            return Ok(Some(image));
        }
        let (ow, oh) = self.bounds;
        let padding = self.padding.unwrap();
        let alpha = image.alpha || padding == Padding::Transparent;
        let c = if alpha { 4 } else { 3 };
        let mut frame = vec![0; ow as usize * oh as usize * c];
        if let Padding::Solid([r, g, b]) = padding {
            for pixel in frame.chunks_exact_mut(c) {
                pixel.copy_from_slice(&[r, g, b, 255][..c]);
            }
        }
        // Odd remainders go to the right or bottom. Padding never flattens
        // transparency inside the selected image.
        let (left, top) = ((ow - w) / 2, (oh - h) / 2);
        let stride = w as usize * image.channels();
        for (row, src) in image.data.chunks_exact(stride).enumerate() {
            let start = ((row + top as usize) * ow as usize + left as usize) * c;
            let dst = &mut frame[start..start + w as usize * c];
            if c == image.channels() {
                dst.copy_from_slice(src);
            } else {
                for (a, b) in src
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .zip(dst.as_chunks_mut::<4>().0)
                {
                    b[..3].copy_from_slice(a);
                    b[3] = 255;
                }
            }
        }
        Ok(Some(Pixels::packed(ow, oh, alpha, frame)))
    }
}
