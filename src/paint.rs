//! GDI is only the presentation step. Image scaling happens once per visible
//! crop with the same alpha-aware Lanczos filter as the encoder. No textures.
use crate::{App, Page, Zoom, view::*};
use imagein::{Crop, Pixels};
use std::{collections::BTreeMap, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::RECT,
    Graphics::Gdi::*,
    UI::Controls::{DRAWITEMSTRUCT, ODS_SELECTED},
};

pub fn rgb(col: Color) -> u32 {
    ((col & 255) << 16) | (col & 0xff00) | (col >> 16)
}
pub fn winrect(r: Rect) -> RECT {
    RECT {
        left: r.x,
        top: r.y,
        right: r.right(),
        bottom: r.bottom(),
    }
}
pub fn from_win(r: RECT) -> Rect {
    rect(r.left, r.top, r.right - r.left, r.bottom - r.top)
}

#[derive(Default)]
pub struct Fonts(BTreeMap<(i32, bool), HFONT>);
impl Fonts {
    pub fn get(&mut self, size: i32, bold: bool) -> HFONT {
        *self.0.entry((size, bold)).or_insert_with(|| unsafe {
            let family = crate::wide("Segoe UI");
            CreateFontW(
                -size,
                0,
                0,
                0,
                if bold { 600 } else { 400 },
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                CLEARTYPE_QUALITY as u32,
                0,
                family.as_ptr(),
            )
        })
    }
}
impl Drop for Fonts {
    fn drop(&mut self) {
        for f in self.0.values() {
            unsafe {
                DeleteObject(*f);
            }
        }
    }
}

struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
}
impl Surface {
    fn new(target: HDC, w: i32, h: i32) -> Option<Self> {
        if w < 1 || h < 1 {
            return None;
        }
        unsafe {
            let dc = CreateCompatibleDC(target);
            if dc.is_null() {
                return None;
            }
            let bitmap = CreateCompatibleBitmap(target, w, h);
            if bitmap.is_null() {
                DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, bitmap);
            SetBkMode(dc, TRANSPARENT as i32);
            Some(Self { dc, bitmap, old })
        }
    }
    fn copy(&self, dst: HDC, r: Rect) {
        unsafe {
            BitBlt(dst, 0, 0, r.w, r.h, self.dc, 0, 0, SRCCOPY);
        }
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}
fn box_at(dc: HDC, r: Rect, fill: Color, border: Color, radius: i32) {
    if r.w < 1 || r.h < 1 {
        return;
    }
    unsafe {
        let brush = GetStockObject(DC_BRUSH);
        SetDCBrushColor(dc, rgb(fill));
        if radius == 0 {
            FillRect(dc, &winrect(r), brush);
        } else {
            let old = SelectObject(dc, brush);
            let pen = SelectObject(dc, GetStockObject(DC_PEN));
            SetDCPenColor(dc, rgb(border));
            RoundRect(dc, r.x, r.y, r.right(), r.bottom(), radius * 2, radius * 2);
            SelectObject(dc, old);
            SelectObject(dc, pen);
        }
    }
}
fn line(dc: HDC, color: Color, width: i32, pts: &[(i32, i32)]) {
    unsafe {
        let pen = CreatePen(PS_SOLID, width.max(1), rgb(color));
        let old = SelectObject(dc, pen);
        MoveToEx(dc, pts[0].0, pts[0].1, null_mut());
        for &(x, y) in &pts[1..] {
            LineTo(dc, x, y);
        }
        SelectObject(dc, old);
        DeleteObject(pen);
    }
}
fn tick(dc: HDC, r: Rect, fill: Color, ink: Color) {
    box_at(dc, r, fill, fill, r.w / 3);
    let xy = |x, y| (r.x + x * r.w / 100, r.y + y * r.h / 100);
    line(
        dc,
        ink,
        (r.w + 4) / 10,
        &[xy(24, 51), xy(41, 68), xy(76, 31)],
    );
}
fn text(dc: HDC, r: Rect, label: &str, font: HFONT, c: Color, align: u32) {
    let w = crate::wide(label);
    unsafe {
        let old = SelectObject(dc, font);
        SetTextColor(dc, rgb(c));
        let flags = DT_NOPREFIX
            | DT_END_ELLIPSIS
            | match align {
                CENTER => DT_CENTER,
                RIGHT => DT_RIGHT,
                _ => DT_LEFT,
            }
            | if align == WRAP {
                DT_WORDBREAK | DT_EDITCONTROL
            } else {
                DT_VCENTER | DT_SINGLELINE
            };
        DrawTextW(dc, w.as_ptr(), -1, &mut winrect(r), flags);
        SelectObject(dc, old);
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Key {
    ptr: usize,
    w: i32,
    h: i32,
    roi: Option<Crop>,
}
struct Frame {
    key: Key,
    bitmap: Vec<u32>,
}
impl Frame {
    fn make(p: &Pixels, key: Key) -> Option<Self> {
        let scaled = p.resized(key.w as u32, key.h as u32, key.roi).ok()?;
        let mut bitmap = Vec::with_capacity((key.w * key.h) as usize);
        for (i, px) in scaled.data.chunks_exact(p.channels()).enumerate() {
            if !p.alpha {
                bitmap.push((u32::from(px[0]) << 16) | (u32::from(px[1]) << 8) | u32::from(px[2]))
            } else {
                let (x, y) = (i as i32 % key.w, i as i32 / key.w);
                let bg = if (x / 12 + y / 12) % 2 == 0 { 246 } else { 217 };
                let a = u32::from(px[3]);
                let value = |v: u8| (u32::from(v) * a + (255 - a) * bg + 127) / 255;
                bitmap.push((value(px[0]) << 16) | (value(px[1]) << 8) | value(px[2]));
            }
        }
        Some(Self { key, bitmap })
    }
    fn blit(&self, dc: HDC, r: Rect) {
        let mut header = BITMAPINFO::default();
        header.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        header.bmiHeader.biWidth = self.key.w;
        header.bmiHeader.biHeight = -self.key.h;
        header.bmiHeader.biPlanes = 1;
        header.bmiHeader.biBitCount = 32;
        header.bmiHeader.biCompression = BI_RGB;
        // SAFETY: packed top-down 32-bit DIB. The buffer lives until the call returns.
        unsafe {
            StretchDIBits(
                dc,
                r.x,
                r.y,
                r.w,
                r.h,
                0,
                0,
                self.key.w,
                self.key.h,
                self.bitmap.as_ptr().cast(),
                &header,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
        }
    }
}
pub struct Placement<'a> {
    pub pixels: &'a Pixels,
    pub dest: Rect,
    pub roi: Option<Crop>,
}
/// In the paired 100% view, one output pixel is one physical display pixel.
/// The source is sampled into the same field of view. "Source 1:1" switches
/// both the pan calculation and the pixel grid to the original.
pub fn placement(app: &App, area: Rect, which: Picture) -> Option<Placement<'_>> {
    let src = &*app.session.photo.as_ref()?.pixels;
    let copy = app.session.proof.as_ref().map_or(src, |p| &*p.pixels);
    let pixels = if which == Picture::Output { copy } else { src };
    let display = if which == Picture::Thumbnail || app.zoom == Zoom::Source {
        src
    } else {
        copy
    };
    let (w, h) = (display.width as i32, display.height as i32);
    let fit = app.zoom == Zoom::Fit || which == Picture::Thumbnail;
    let (dw, dh, roi) = if fit {
        let scale = (area.w as f64 / w as f64)
            .min(area.h as f64 / h as f64)
            .min(1.0);
        (
            (w as f64 * scale).round() as i32,
            (h as f64 * scale).round() as i32,
            None,
        )
    } else {
        let dw = w.min(area.w);
        let dh = h.min(area.h);
        let x = (app.center.0 * w as f64 - dw as f64 / 2.)
            .round()
            .clamp(0., (w - dw) as f64);
        let y = (app.center.1 * h as f64 - dh as f64 / 2.)
            .round()
            .clamp(0., (h - dh) as f64);
        let sx = pixels.width as f64 / w as f64;
        let sy = pixels.height as f64 / h as f64;
        (
            dw,
            dh,
            Some((
                x * sx,
                y * sy,
                (dw as f64 * sx).min(pixels.width as f64 - x * sx),
                (dh as f64 * sy).min(pixels.height as f64 - y * sy),
            )),
        )
    };
    let dest = rect(
        area.x + (area.w - dw) / 2,
        area.y + (area.h - dh) / 2,
        dw.max(1),
        dh.max(1),
    );
    Some(Placement { pixels, dest, roi })
}

#[derive(Default)]
pub struct Painter {
    pub fonts: Fonts,
    frames: [Option<Frame>; 3],
}
impl Painter {
    pub fn clear(&mut self) {
        self.frames = Default::default()
    }
    pub fn clear_result(&mut self) {
        self.frames[Picture::Output as usize] = None
    }
    fn draw_image(&mut self, app: &App, dc: HDC, area: Rect, which: Picture) {
        let Some(Placement { pixels, dest, roi }) = placement(app, area, which) else {
            return;
        };
        let entry = &mut self.frames[which as usize];
        // Bound the cached fit-to-window surface on very large desktops.
        let cap = (2_400_000. / (dest.w as f64 * dest.h as f64))
            .sqrt()
            .min(1.);
        let key = Key {
            ptr: pixels.data.as_ptr() as usize,
            w: ((dest.w as f64 * cap).round() as i32).max(1),
            h: ((dest.h as f64 * cap).round() as i32).max(1),
            roi,
        };
        if entry.as_ref().is_none_or(|f| f.key != key) {
            *entry = Frame::make(pixels, key);
        }
        if let Some(frame) = entry {
            frame.blit(dc, dest)
        }
    }
    pub fn window(&mut self, app: &App, target: HDC, r: Rect) {
        let Some(surface) = Surface::new(target, r.w, r.h) else {
            return;
        };
        let dc = surface.dc;
        let p = app.palette();
        let scene = &app.scene;
        let scale = app.scale;
        if app.theme == 2 && !app.quick {
            for y in 0..r.h {
                let k = (y * 100 / r.h) as u32;
                let tint = if k <= 55 {
                    blend(0xffe4d1, 0xeee5ff, k * 100 / 55)
                } else {
                    blend(0xeee5ff, 0xd5e4fa, (k - 55) * 100 / 45)
                };
                box_at(dc, rect(0, y, r.w, 1), tint, tint, 0);
            }
        } else {
            box_at(dc, r, if app.quick { p.paper } else { p.bg }, 0, 0);
        }
        let px = |n: i32| (n as f32 * scale).round() as i32;
        let move_rect = |mut a: Rect| {
            a.y -= scene.offset;
            a.scale(scale)
        };
        for draw in &scene.draws {
            match draw {
                Draw::Box(a, c, b, rad) => box_at(dc, move_rect(*a), *c, *b, px(*rad)),
                Draw::Label(a, label, c, size, bold, align) => text(
                    dc,
                    move_rect(*a),
                    label,
                    self.fonts.get(px(*size), *bold),
                    *c,
                    *align,
                ),
                Draw::Tick(a, c, b) => tick(dc, move_rect(*a), *c, *b),
                Draw::Image(a, kind) => self.draw_image(app, dc, move_rect(*a), *kind),
            }
        }
        let focused = app.focus_id();
        if let Some(node) = scene.node(focused)
            && node.face == Face::Edit
        {
            let mut r = node.r;
            r.y -= scene.offset;
            let h = match node.id {
                MAX if node.size == 18 => 37,
                MAX => 48,
                CUSTOM if node.size == 14 => 33,
                CUSTOM => 39,
                _ => 41,
            };
            let outer = rect(r.x - 11, r.y - (h - r.h) / 2 - 1, r.w + 22, h).scale(scale);
            box_at(dc, outer, p.focus, p.focus, px(9));
            box_at(dc, outer.inset(px(2)), p.paper, p.paper, px(7));
        }
        surface.copy(target, r);
    }
    pub fn button(&mut self, app: &App, item: &DRAWITEMSTRUCT) {
        let Some(n) = app.scene.node(item.CtlID as Id) else {
            return;
        };
        let p = app.palette();
        let r = from_win(item.rcItem);
        let Some(surface) = Surface::new(item.hDC, r.w, r.h) else {
            return;
        };
        let dc = surface.dc;
        let px = |n: i32| (n as f32 * app.scale).round() as i32;
        let focus = n.id == app.focus_id();
        let pressed = item.itemState & ODS_SELECTED != 0;
        let selected = matches!(n.face, Face::Selected | Face::Toggle(true))
            || matches!(n.face,Face::Swatch(c) if c==p.brand);
        let (mut fill, border, ink) = if !n.enabled {
            (p.bg, p.edge, p.mute)
        } else if n.face == Face::Primary {
            (p.brand, p.brand, p.on)
        } else if selected {
            (p.tint, p.brand, p.brand)
        } else if n.face == Face::Flat {
            (p.paper, p.paper, p.brand)
        } else {
            (p.paper, p.edge, p.ink)
        };
        if pressed {
            fill = blend(fill, p.ink, 10)
        }
        let outside = if app.page == Page::Main && !app.quick && n.r.y < 54 {
            if app.theme == 2 { 0xffe4d1 } else { p.bg }
        } else {
            p.paper
        };
        box_at(dc, r, outside, outside, 0);
        if focus {
            box_at(dc, r, p.focus, p.focus, px(9));
            box_at(dc, r.inset(px(2)), p.paper, p.paper, px(7));
        }
        let a = r.inset(if focus { px(3) } else { 0 });
        box_at(dc, a, fill, border, px(8));
        let mut label = r.inset(px(4));
        let mut align = CENTER;
        match n.face {
            Face::Dropdown => {
                let x = r.w - px(15);
                let y = r.h / 2;
                line(
                    dc,
                    ink,
                    px(2),
                    &[
                        (x - px(4), y - px(2)),
                        (x, y + px(2)),
                        (x + px(4), y - px(2)),
                    ],
                );
                align = LEFT;
                label.x = px(11);
                label.w = r.w - px(34);
            }
            Face::Toggle(on) => {
                let sq = rect(px(11), (r.h - px(17)) / 2, px(17), px(17));
                if on {
                    tick(dc, sq, p.brand, p.on)
                } else {
                    box_at(dc, sq, p.paper, p.mute, px(4))
                }
                align = LEFT;
                label.x = px(39);
                label.w = r.w - px(46);
            }
            Face::Swatch(c) => {
                box_at(
                    dc,
                    rect(px(10), r.h / 2 - px(6), px(12), px(12)),
                    c,
                    c,
                    px(6),
                );
                label.x += px(15);
                label.w -= px(15);
            }
            _ => {}
        }
        text(
            dc,
            label,
            &n.text,
            self.fonts.get(px(n.size), true),
            ink,
            align,
        );
        surface.copy(item.hDC, r);
    }
}
