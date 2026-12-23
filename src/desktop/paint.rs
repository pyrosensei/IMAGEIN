//! GDI is only the presentation step. Image scaling happens once per visible
//! crop with the same alpha-aware Lanczos filter as the encoder. No textures.
mod icons;
mod rounded;
use crate::{App, Page, Zoom, view::*};
pub(crate) use icons::Icon;
use imagein::{
    Crop, Pixels,
    jobs::{DISPLAY_PIXELS, Viewport},
};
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
    if radius > 0 && rounded::paint(dc, r, fill, border, radius) {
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
fn selection(dc: HDC, image: Rect, r: Rect, color: Color, width: i32) {
    let (x, y, b, t) = (r.x, r.y, r.right() - 1, r.bottom() - 1);
    if let Some(shade) = Surface::new(dc, 1, 1) {
        box_at(shade.dc, rect(0, 0, 1, 1), 0x10121b, 0, 0);
        for area in [
            rect(image.x, image.y, image.w, y - image.y),
            rect(image.x, t + 1, image.w, image.bottom() - t - 1),
            rect(image.x, y, x - image.x, r.h),
            rect(b + 1, y, image.right() - b - 1, r.h),
        ] {
            if area.w > 0 && area.h > 0 {
                unsafe {
                    GdiAlphaBlend(
                        dc,
                        area.x,
                        area.y,
                        area.w,
                        area.h,
                        shade.dc,
                        0,
                        0,
                        1,
                        1,
                        BLENDFUNCTION {
                            BlendOp: 0,
                            BlendFlags: 0,
                            SourceConstantAlpha: 149,
                            AlphaFormat: 0,
                        },
                    );
                }
            }
        }
    }
    let path = [(x, y), (b, y), (b, t), (x, t), (x, y)];
    line(dc, color, width + 2, &path);
    line(dc, 0xffffff, width, &path);
    for (u, v) in &path[..4] {
        box_at(dc, rect(u - 4, v - 4, 9, 9), 0xffffff, color, 3);
    }
}
fn tick(dc: HDC, r: Rect, fill: Color, ink: Color) {
    box_at(dc, r, fill, fill, r.w / 3);
    Icon::Check.paint(dc, r.inset((r.w / 7).max(2)), ink, fill);
}

fn dawn(y: i32, h: i32) -> Color {
    let k = (y * 100 / h) as u32;
    if k <= 55 {
        blend(0xffe4d1, 0xeee5ff, k * 100 / 55)
    } else {
        blend(0xeee5ff, 0xd5e4fa, (k - 55) * 100 / 45)
    }
}
fn artwork(dc: HDC, r: Rect, p: Palette, mat: Color) {
    // Two overlapping prints, lit from the top left. All colors follow the accent.
    let mut pixels = Vec::with_capacity((r.w * r.h) as usize);
    let scale = r.w as f32 / 160.;
    let card = |x: f32, y: f32, w: f32, h: f32, r: f32| {
        let dx = (x.abs() - w + r).max(0.);
        let dy = (y.abs() - h + r).max(0.);
        ((r - (dx * dx + dy * dy).sqrt()) * scale + 0.5).clamp(0., 1.)
    };
    let mix = |a, b, t: f32| blend(a, b, (100. * t) as u32);
    for iy in 0..r.h {
        for ix in 0..r.w {
            let x = ix as f32 / scale - 78.;
            let y = iy as f32 / scale - 56.;
            let mut col = mat;
            for (offset, turn, tone) in [(-12., -0.17, 22), (10., 0.13, 50)] {
                let u = x - offset;
                let v = y + 6.;
                col = mix(
                    col,
                    blend(mat, p.brand, tone),
                    card(u + turn * v, v - turn * u, 50., 36., 9.),
                );
            }
            let u = x + 3.;
            let v = y - 4.;
            col = mix(col, blend(mat, p.ink, 10), card(u, v - 3., 52., 39., 10.));
            col = mix(col, p.paper, card(u, v, 52., 39., 10.));
            let mut scene = blend(p.tint, p.brand, ((v + 40.).clamp(0., 80.) * 0.27) as u32);
            scene = mix(scene, 0xffb363, card(u - 20., v + 15., 8., 8., 8.));
            scene = mix(
                scene,
                blend(p.tint, p.brand, 53),
                ((v + 9. - (u + 18.).abs() * 0.88) * scale + 0.5).clamp(0., 1.),
            );
            scene = mix(
                scene,
                p.brand,
                ((v + 1. - (u - 16.).abs() * 0.67) * scale + 0.5).clamp(0., 1.),
            );
            col = mix(col, scene, card(u, v, 46., 33., 6.));
            pixels.push(col);
        }
    }
    Frame::blit(dc, r, r.w, r.h, &pixels);
    let badge = rect(
        r.x + (116. * scale) as i32,
        r.y + (68. * scale) as i32,
        (36. * scale) as i32,
        (36. * scale) as i32,
    );
    box_at(dc, badge, p.paper, p.paper, badge.w / 2);
    tick(dc, badge.inset((3. * scale) as i32), p.brand, p.on);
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
    fn blit(dc: HDC, r: Rect, w: i32, h: i32, bitmap: &[u32]) {
        if w <= 0 || h <= 0 || bitmap.len() != w as usize * h as usize {
            return;
        }
        let mut header = BITMAPINFO::default();
        header.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        header.bmiHeader.biWidth = w;
        header.bmiHeader.biHeight = -h;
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
                w,
                h,
                bitmap.as_ptr().cast(),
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
fn view_budget(app: &App) -> f64 {
    let sides = if app.compare && app.zoom != Zoom::Source {
        2
    } else {
        1
    };
    f64::from(DISPLAY_PIXELS / sides)
}
impl Placement<'_> {
    fn viewport(&self, app: &App, which: Picture) -> Option<Viewport> {
        if which == Picture::Thumbnail && app.page != Page::Editor {
            return None;
        }
        let (w, h) = (self.dest.w as f64, self.dest.h as f64);
        if self.roi.is_none() && w <= self.pixels.width as f64 && h <= self.pixels.height as f64 {
            return None;
        }
        let cap = (view_budget(app) / (w * h)).sqrt().min(1.);
        Some(Viewport {
            width: ((w * cap).floor() as u32).max(1),
            height: ((h * cap).floor() as u32).max(1),
            region: self.roi,
        })
    }
}

pub(crate) fn request_display(app: &mut App) {
    let mut sides = [None, None];
    if app.page == Page::Editor || (app.page == Page::Main && !app.quick) {
        for draw in &app.scene.draws {
            if let Draw::Image(r, which) = draw {
                let area = rect(r.x, r.y - app.scene.offset, r.w, r.h).scale(app.scale);
                if let Some(pos) = placement(app, area, *which) {
                    sides[usize::from(*which == Picture::Output)] = pos.viewport(app, *which);
                }
            }
        }
    }
    app.session.request_display(sides[0], sides[1]);
}
/// In the paired 100% view, one output pixel is one physical display pixel.
/// The source is sampled into the same field of view. "Source 1:1" switches
/// both the pan calculation and the pixel grid to the original.
pub fn placement(app: &App, area: Rect, which: Picture) -> Option<Placement<'_>> {
    let src = &*app.session.photo.as_ref()?.pixels;
    let copy = app.session.proof.as_ref().map_or(src, |p| &*p.pixels);
    let pixels = if which == Picture::Output { copy } else { src };
    let display = if (which == Picture::Source && app.geometry != Default::default())
        || which == Picture::Thumbnail
        || app.zoom == Zoom::Source
    {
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
        // Constrain the visible region on large monitors instead of shrinking
        // a 100% crop. The entire region stays available through panning.
        let mut dw = w.min(area.w).max(1);
        let mut dh = h.min(area.h).max(1);
        let cap = (view_budget(app) / (dw as f64 * dh as f64)).sqrt().min(1.);
        dw = ((dw as f64 * cap).floor() as i32).max(1);
        dh = ((dh as f64 * cap).floor() as i32).max(1);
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
    let dest = if app.page == Page::Editor {
        area
    } else {
        rect(
            area.x + (area.w - dw) / 2,
            area.y + (area.h - dh) / 2,
            dw.max(1),
            dh.max(1),
        )
    };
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
        let Some(pos) = placement(app, area, which) else {
            return;
        };
        let Placement { pixels, dest, roi } = pos;
        if let Some(view) = pos.viewport(app, which) {
            if let Some(bitmap) = app.session.display_pixels(which == Picture::Output, view) {
                Frame::blit(dc, dest, view.width as i32, view.height as i32, bitmap);
                return;
            }
            if roi.is_some() {
                let note = if app.session.display_failed() {
                    "Detail unavailable. Reopen the image."
                } else if app.session.stage == imagein::jobs::Stage::Error {
                    "Correct the request or switch to Fit."
                } else {
                    "Loading detail…"
                };
                text(
                    dc,
                    area,
                    note,
                    self.fonts.get((14. * app.scale).round() as i32, false),
                    app.palette().mute,
                    CENTER,
                );
                return;
            }
        }
        let entry = &mut self.frames[which as usize];
        // While a fit is rendering, paint only the verified thumbnail.
        let cap = 1f64
            .min(pixels.width as f64 / dest.w as f64)
            .min(pixels.height as f64 / dest.h as f64);
        let key = Key {
            ptr: pixels.data.as_ptr() as usize,
            w: ((dest.w as f64 * cap).round() as i32).max(1),
            h: ((dest.h as f64 * cap).round() as i32).max(1),
            roi: None,
        };
        if entry.as_ref().is_none_or(|f| f.key != key) {
            *entry = Frame::make(pixels, key);
        }
        if let Some(frame) = entry {
            Frame::blit(dc, dest, frame.key.w, frame.key.h, &frame.bitmap)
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
                let tint = dawn(y, r.h);
                box_at(dc, rect(0, y, r.w, 1), tint, tint, 0);
            }
        } else {
            box_at(dc, r, p.bg, 0, 0);
        }
        let px = |n: i32| (n as f32 * scale).round() as i32;
        let move_rect = |mut a: Rect| {
            a.y -= scene.offset;
            a.scale(scale)
        };
        for draw in &scene.draws {
            match draw {
                Draw::Artwork(r, mat) => artwork(dc, move_rect(*r), p, *mat),
                Draw::Symbol(r, icon, ink, bg) => icon.paint(dc, move_rect(*r), *ink, *bg),
                Draw::Box(a, c, b, rad) => box_at(dc, move_rect(*a), *c, *b, px(*rad)),
                Draw::Label(a, label, c, size, bold, align) => text(
                    dc,
                    move_rect(*a),
                    label,
                    self.fonts.get(px(*size), *bold),
                    *c,
                    *align,
                ),
                Draw::Selection(a, r, c) => selection(dc, move_rect(*a), move_rect(*r), *c, px(1)),
                Draw::Tick(a, c, b) => tick(dc, move_rect(*a), *c, *b),
                Draw::Image(a, kind) => self.draw_image(app, dc, move_rect(*a), *kind),
            }
        }
        if let Some(field) = scene.node(app.focus_id()).and_then(|n| n.field) {
            let outer = move_rect(field);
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
        let selected = matches!(n.face, Face::Selected | Face::Segment(true))
            || matches!(n.face,Face::Swatch(c) if c==p.brand);
        let track = p.track();
        let segment = matches!(n.face, Face::Segment(_));
        let outside = if segment {
            track
        } else if app.quick
            && app.page == Page::Main
            && matches!(
                n.id,
                SAVE | ELSEWHERE
                    | RESTART
                    | RETRY
                    | COPY
                    | SHOW
                    | DONE
                    | AUTO_Q
                    | TRY_WEBP
                    | THUMBNAIL
                    | RAISE
            )
        {
            p.bg
        } else {
            p.paper
        };
        let (mut fill, border, mut ink) = match n.face {
            Face::Segment(true) => (p.brand, p.brand, p.on),
            Face::Segment(false) => (track, track, p.mute),
            Face::Tool => (p.paper, p.paper, p.ink),
            Face::Primary => (p.brand, p.brand, p.on),
            Face::Flat => (p.paper, p.paper, p.brand),
            Face::Toggle(_) => (track, track, p.ink),
            _ if selected => (p.tint, p.brand, p.brand),
            _ => (p.paper, p.edge, p.ink),
        };
        let strong = matches!(n.face, Face::Primary | Face::Segment(true));
        let mut border = if strong {
            blend(fill, 0x000000, 12)
        } else {
            border
        };
        if !n.enabled {
            if n.face != Face::Tool {
                fill = track;
                border = track;
            }
            ink = blend(p.mute, p.paper, 14);
        } else if pressed {
            fill = blend(fill, 0x000000, 13)
        } else if app.hover == Some(n.id) {
            if strong {
                fill = blend(fill, p.on, 9)
            } else {
                fill = blend(fill, p.brand, 9);
                border = if n.face == Face::Tool || segment {
                    fill
                } else {
                    p.brand
                };
            }
        }
        box_at(dc, r, outside, outside, 0);
        let radius = if segment { 7 } else { 9 };
        if focus {
            let ring = if strong { p.ink } else { p.focus };
            box_at(dc, r, ring, ring, px(radius));
            if strong {
                box_at(dc, r.inset(px(2)), outside, outside, px(radius - 2));
            }
            border = fill;
        }
        let inset = if !focus {
            0
        } else if strong {
            3
        } else {
            2
        };
        box_at(dc, r.inset(px(inset)), fill, border, px(radius - inset));
        let mut label = r.inset(px(if segment { 1 } else { 4 }));
        let mut align = CENTER;
        let font = self
            .fonts
            .get(px(n.size), strong || selected || n.face == Face::Dropdown);
        match n.face {
            _ if (THEME..THEME + 3).contains(&n.id) => {
                // Miniature layout with the user's current accent in each surface.
                let theme = (n.id - THEME) as usize;
                let colors = colors(theme, app.accent);
                let tile = rect(px(10), px(10), r.w - px(20), px(55));
                if theme == 2 {
                    for i in 0..tile.h {
                        let c = dawn(i, tile.h);
                        box_at(dc, rect(tile.x, tile.y + i, tile.w, 1), c, c, 0)
                    }
                } else {
                    box_at(dc, tile, colors.bg, colors.edge, px(5));
                }
                let a = tile.inset(px(5));
                let left = a.w * 53 / 100;
                box_at(
                    dc,
                    rect(a.x, a.y, left, a.h),
                    colors.paper,
                    colors.edge,
                    px(4),
                );
                box_at(
                    dc,
                    rect(a.x + px(4), a.y + px(4), left - px(8), a.h - px(8)),
                    colors.mat,
                    colors.mat,
                    px(3),
                );
                let side = px(20);
                Icon::Image.paint(
                    dc,
                    rect(a.x + (left - side) / 2, a.y + (a.h - side) / 2, side, side),
                    colors.brand,
                    colors.mat,
                );
                let right = rect(a.x + left + px(3), a.y, a.w - left - px(3), a.h);
                box_at(dc, right, colors.paper, colors.edge, px(4));
                for (y, c) in [(6, colors.edge), (15, colors.tint), (30, colors.brand)] {
                    box_at(
                        dc,
                        rect(
                            right.x + px(4),
                            right.y + px(y),
                            right.w - px(8),
                            px(if y == 30 { 10 } else { 5 }),
                        ),
                        c,
                        c,
                        px(2),
                    );
                }
                label.y = tile.bottom();
                label.h = r.h - label.y - px(2);
            }
            Face::Dropdown if n.enabled => {
                let s = px(15);
                Icon::Chevron.paint(dc, rect(r.w - px(24), (r.h - s) / 2, s, s), ink, fill);
                align = LEFT;
                label.x = px(11);
                label.w = r.w - px(36);
            }
            Face::Toggle(on) => {
                let sq = rect(px(11), (r.h - px(18)) / 2, px(18), px(18));
                if on {
                    tick(dc, sq, p.brand, p.on)
                } else {
                    box_at(dc, sq, p.paper, p.mute, px(5))
                }
                align = LEFT;
                label.x = px(39);
                label.w = r.w - px(47);
            }
            Face::Swatch(c) => {
                let sq = rect(px(9), (r.h - px(17)) / 2, px(17), px(17));
                box_at(dc, sq, c, c, sq.w / 2);
                if selected {
                    Icon::Check.paint(dc, sq.inset(px(2)), p.on, c)
                }
                label.x += px(20);
                label.w -= px(20);
            }
            _ => {
                let icon = match n.id {
                    OPEN | RETRY => Some(Icon::Open),
                    MODE => Some(if app.quick {
                        Icon::Expand
                    } else {
                        Icon::Compact
                    }),
                    UPDATES => Some(Icon::Refresh),
                    EXPLORER | SHOW => Some(Icon::Folder),
                    APPEARANCE => Some(Icon::Palette),
                    COMPARE => Some(Icon::Compare),
                    DETAILS => Some(Icon::Sliders),
                    crate::editor::OPEN => Some(Icon::Crop),
                    SAVE if app.session.proof.as_ref().is_some_and(|c| c.original) => {
                        Some(Icon::Check)
                    }
                    SAVE => Some(Icon::Save),
                    COPY => Some(Icon::Copy),
                    DONE => Some(Icon::Check),
                    _ => None,
                };
                if let Some(icon) = icon {
                    let mut extent = windows_sys::Win32::Foundation::SIZE::default();
                    let words = crate::wide(&n.text);
                    unsafe {
                        let old = SelectObject(dc, font);
                        GetTextExtentPoint32W(
                            dc,
                            words.as_ptr(),
                            words.len() as i32 - 1,
                            &mut extent,
                        );
                        SelectObject(dc, old);
                    }
                    let side = px(18);
                    let space = side + px(7);
                    if extent.cx + space + px(8) <= r.w {
                        let x = (r.w - extent.cx - space) / 2;
                        let color = if n.face == Face::Tool && n.enabled {
                            p.brand
                        } else {
                            ink
                        };
                        icon.paint(dc, rect(x, (r.h - side) / 2, side, side), color, fill);
                        label.x += space;
                        label.w -= space;
                    }
                }
            }
        }
        text(dc, label, &n.text, font, ink, align);
        surface.copy(item.hDC, r);
    }
}
