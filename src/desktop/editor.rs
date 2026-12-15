//! Crop and exact canvas drafts stay separate from the verified recipe.
//! Only Apply changes the job. Coordinates are always upright, in pixels.
mod layout;
mod selection;

use crate::{
    App, Page,
    view::{Draw, HEIGHT, Id, WIDTH},
};
use imagein::{Exact, Format, Geometry, Padding, Region, Request};
use selection::{Drag, full, matched};

pub(crate) const OPEN: Id = 100;
pub(crate) const X: Id = 101;
const Y: Id = 102;
const W: Id = 103;
const H: Id = 104;
const EXACT: Id = 105;
const OUT_W: Id = 106;
const OUT_H: Id = 107;
const NONE: Id = 108;
const WHITE: Id = 109;
const CLEAR: Id = 110;
const RGB: Id = 111;
const HEX: Id = 112;
const MATCH: Id = 113;
const RESET: Id = 114;
const CANCEL: Id = 115;
const APPLY: Id = 116;

pub(crate) fn is_editor_field(id: Id) -> bool {
    matches!(id, X | Y | W | H | OUT_W | OUT_H | HEX)
}

#[derive(Default)]
pub(crate) struct Editor {
    source: (u32, u32),
    exact: bool,
    padding: Id,
    drag: Option<Drag>,
}

fn rgb(input: &str) -> Result<[u8; 3], String> {
    let value = input.trim().strip_prefix('#').unwrap_or(input.trim());
    if value.len() != 6 || !value.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Enter six hex digits, for example 194B83.".into());
    }
    let [_, r, g, b] = u32::from_str_radix(value, 16).unwrap().to_be_bytes();
    Ok([r, g, b])
}

fn content(region: Region, target: (u32, u32)) -> Result<(u32, u32), String> {
    if target.0.max(target.1) > 8192 || u64::from(target.0) * u64::from(target.1) > 32_000_000 {
        return Err("Use at most 8,192 px per side and 32 million pixels total.".into());
    }
    Request {
        max_width: Some(target.0),
        max_height: Some(target.1),
        ..Default::default()
    }
    .bounds(region.width, region.height)
}

impl App {
    fn write_crop(&mut self, r: Region) {
        for (id, v) in [(X, r.x), (Y, r.y), (W, r.width), (H, r.height)] {
            if self.fields.get(&id).is_none_or(|s| s != &v.to_string()) {
                self.set_text(id, &v.to_string());
            }
        }
    }

    fn init_editor(&mut self, g: Geometry) {
        let r = g.crop.unwrap_or_else(|| full(self.editor.source));
        self.write_crop(r);
        self.editor.exact = g.exact.is_some();
        let ex = g.exact.unwrap_or(Exact {
            width: r.width,
            height: r.height,
            padding: None,
        });
        self.set_text(OUT_W, &ex.width.to_string());
        self.set_text(OUT_H, &ex.height.to_string());
        let mut hex = "194B83".to_owned();
        self.editor.padding = match ex.padding {
            None => NONE,
            Some(Padding::Transparent) => CLEAR,
            Some(Padding::Solid([255, 255, 255])) => WHITE,
            Some(Padding::Solid([r, g, b])) => {
                hex = format!("{r:02X}{g:02X}{b:02X}");
                RGB
            }
        };
        self.set_text(HEX, &hex);
        self.editor.drag = None;
    }

    pub(crate) fn open_editor(&mut self) {
        let Some(src) = self.session.photo.as_ref() else {
            return;
        };
        self.editor.source = src.pixels.dims();
        self.init_editor(self.geometry);
        self.activate_page(Page::Editor);
    }

    fn editor_number(&self, id: Id) -> Result<u32, String> {
        let s = self.fields[&id].trim();
        if !s.is_empty()
            && s.bytes().all(|b| b.is_ascii_digit())
            && let Ok(n) = s.parse::<u32>()
            && (n > 0 || matches!(id, X | Y))
            && n <= 8192
        {
            return Ok(n);
        }
        Err("Enter whole pixels. Only X and Y can be zero.".into())
    }
    fn read_crop(&self) -> Result<Region, String> {
        let r = Region {
            x: self.editor_number(X)?,
            y: self.editor_number(Y)?,
            width: self.editor_number(W)?,
            height: self.editor_number(H)?,
        };
        let (w, h) = self.editor.source;
        r.check(w, h)?;
        Ok(r)
    }
    fn canvas(&self) -> Result<(u32, u32), String> {
        Ok((self.editor_number(OUT_W)?, self.editor_number(OUT_H)?))
    }

    fn draft(&self) -> Result<Geometry, String> {
        let r = self.read_crop()?;
        let crop = (r != full(self.editor.source)).then_some(r);
        let exact = if self.editor.exact {
            let (width, height) = self.canvas()?;
            let needs_pad = content(r, (width, height))? != (width, height);
            let padding = match self.editor.padding {
                WHITE => Some(Padding::Solid([255; 3])),
                CLEAR if needs_pad && self.format == Some(Format::Jpg) => {
                    return Err("JPG needs solid padding. Choose white or RGB.".into());
                }
                CLEAR => Some(Padding::Transparent),
                RGB => Some(Padding::Solid(rgb(&self.fields[&HEX])?)),
                _ if needs_pad && (width > r.width || height > r.height) => {
                    return Err(
                        "The selection is smaller. Choose padding or a smaller canvas.".into(),
                    );
                }
                _ if needs_pad => {
                    return Err("Match the crop ratio or choose padding. No stretching.".into());
                }
                _ => None,
            };
            Some(Exact {
                width,
                height,
                padding,
            })
        } else {
            None
        };
        Ok(Geometry { crop, exact })
    }

    fn conflicts(&self, g: Geometry) -> (bool, bool, bool) {
        let clear_keep = self.keep
            && (g.crop.is_some()
                || g.exact
                    .is_some_and(|e| (e.width, e.height) != self.editor.source));
        let conflict = |id: Id, val: u32| {
            let raw = self.fields[&id].trim();
            !raw.is_empty() && raw.parse::<u32>().is_ok_and(|limit| limit < val)
        };
        let (cw, ch) = g.exact.map_or((false, false), |e| {
            (conflict(WIDTH, e.width), conflict(HEIGHT, e.height))
        });
        (clear_keep, cw, ch)
    }
    pub(crate) fn editor_command(&mut self, id: Id) {
        if self.page != Page::Editor {
            return;
        }
        match id {
            CANCEL => {
                self.activate_page(Page::Main);
                return;
            }
            RESET => self.init_editor(Geometry::default()),
            EXACT => self.editor.exact = !self.editor.exact,
            NONE..=RGB => self.editor.padding = id,
            MATCH => {
                if let (Ok(r), Ok(target)) = (self.read_crop(), self.canvas())
                    && let Some(r) = matched(r, target)
                {
                    self.write_crop(r);
                }
            }
            _ if id == APPLY || is_editor_field(id) => {
                let Ok(g) = self.draft() else { return };
                let (keep, width, height) = self.conflicts(g);
                if keep {
                    self.keep = false;
                }
                if width {
                    self.set_text(WIDTH, "");
                }
                if height {
                    self.set_text(HEIGHT, "");
                }
                self.geometry = g;
                self.shrink = false;
                self.zoom = crate::Zoom::Fit;
                self.center = (0.5, 0.5);
                self.white = false;
                self.activate_page(Page::Main);
                self.edited(false);
                return;
            }
            _ => return,
        }
        self.layout();
        match id {
            RESET => self.focus(X, true),
            RGB => self.focus(HEX, true),
            EXACT if self.editor.exact => self.focus(OUT_W, true),
            _ => {}
        }
    }
    pub(crate) fn editor_nudge(&mut self, id: Id, step: i32) -> bool {
        if !is_editor_field(id) || id == HEX {
            return false;
        }
        let (w, h) = self.editor.source;
        let max = match id {
            X => w.saturating_sub(self.editor_number(W).unwrap_or(1)),
            Y => h.saturating_sub(self.editor_number(H).unwrap_or(1)),
            W => w
                .saturating_sub(self.editor_number(X).unwrap_or_default())
                .max(1),
            H => h
                .saturating_sub(self.editor_number(Y).unwrap_or_default())
                .max(1),
            _ => 8192,
        };
        let min = i32::from(!matches!(id, X | Y));
        let value =
            (self.editor_number(id).unwrap_or_default() as i32 + step).clamp(min, max as i32);
        self.set_text(id, &value.to_string());
        self.layout();
        self.focus(id, true);
        true
    }

    pub(crate) fn editor_down(&mut self, x: i32, y: i32) -> bool {
        if self.page != Page::Editor {
            return false;
        }
        let Some(image) = self.scene.draws.iter().find_map(|draw| match draw {
            Draw::Selection(r, ..) => Some(*r),
            _ => None,
        }) else {
            return false;
        };
        let image =
            crate::view::rect(image.x, image.y - self.scroll, image.w, image.h).scale(self.scale);
        let Ok(r) = self.read_crop() else {
            return false;
        };
        self.editor.drag = Drag::start(
            image,
            self.editor.source,
            r,
            (x, y),
            (9. * self.scale).round() as i32,
        );
        self.editor.drag.is_some()
    }
    pub(crate) fn editor_move(&mut self, x: i32, y: i32) {
        if self.page == Page::Editor
            && let Some(drag) = self.editor.drag
        {
            let r = drag.moved((x, y));
            if self.read_crop() != Ok(r) {
                self.write_crop(r);
                self.layout();
            }
        }
    }
    pub(crate) fn editor_up(&mut self) {
        self.editor.drag = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rgb_requires_three_bytes() {
        assert_eq!(rgb("#194b83"), Ok([25, 75, 131]));
        assert_eq!(rgb("FFFFFF "), Ok([255; 3]));
        for bad in ["", "ＦＦ", "12xyz3", "1234", "##abcdef", "deadbeef"] {
            assert!(rgb(bad).is_err())
        }
    }
    #[test]
    fn exact_content_respects_bounds_without_upscaling() {
        assert_eq!(content(full((1024, 656)), (512, 512)), Ok((512, 328)));
        assert_eq!(content(full((77, 90)), (900, 900)), Ok((77, 90)));
        assert!(content(full((90, 90)), (8192, 8192)).is_err());
    }
}
