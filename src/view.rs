//! Device-independent layout. The native host creates named buttons and
//! standard edit controls from the interactive nodes in this scene.
use crate::{App, Page, Zoom};
use imagein::{Format, Unit, display_limit, jobs::Stage};

pub type Color = u32;
pub type Id = u16;
pub const UPDATES: Id = 120;
pub const CHECK: Id = 121;
pub const DAILY: Id = 122;
pub const RELEASE: Id = 123;
pub const MAX: Id = 10;
pub const MAX_LABEL: Id = 9;
pub const UNIT: Id = 11;
pub const PRESET: Id = 20;
pub const FORMAT: Id = 30;
pub const QUALITY: Id = 31;
pub const CUSTOM: Id = 32;
pub const DETAILS: Id = 33;
pub const WHITE: Id = 34;
pub const SAVE: Id = 40;
pub const ELSEWHERE: Id = 41;
pub const SHOW: Id = 42;
pub const COPY: Id = 43;
pub const DONE: Id = 44;
pub const MODE: Id = 45;
pub const OPEN: Id = 46;
pub const COMPARE: Id = 47;
pub const FIT: Id = 48;
pub const ACTUAL: Id = 49;
pub const NATIVE: Id = 50;
pub const APPEARANCE: Id = 51;
pub const EXPLORER: Id = 52;
pub const BACK: Id = 53;
pub const THEME: Id = 55;
pub const ACCENT: Id = 60;
pub const KEEP: Id = 70;
pub const FRESH: Id = 71;
pub const SHRINK: Id = 72;
pub const WIDTH_LABEL: Id = 73;
pub const WIDTH: Id = 74;
pub const HEIGHT_LABEL: Id = 75;
pub const HEIGHT: Id = 76;
pub const ADD: Id = 80;
pub const REMOVE: Id = 81;
pub const RESULT: Id = 85;
pub const SOURCE: Id = 86;
pub const RESTART: Id = 87;
pub const AUTO_Q: Id = 89;
pub const RAISE: Id = 90;
pub const THUMBNAIL: Id = 91;
pub const TRY_WEBP: Id = 92;
pub const CLEAR_BOUNDS: Id = 93;
pub const RETRY: Id = 88;
pub const PRESETS: [usize; 4] = [50, 100, 200, 500];
pub const THEMES: [&str; 3] = ["Light", "Dark", "Dawn"];
pub const ACCENTS: [&str; 4] = ["Iris", "Jade", "Berry", "Clay"];

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
pub fn rect(x: i32, y: i32, w: i32, h: i32) -> Rect {
    Rect { x, y, w, h }
}
impl Rect {
    pub fn right(self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(self) -> i32 {
        self.y + self.h
    }
    pub fn contains(self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.right() && y < self.bottom()
    }
    pub fn inset(self, n: i32) -> Self {
        rect(self.x + n, self.y + n, self.w - 2 * n, self.h - 2 * n)
    }
    pub fn scale(self, s: f32) -> Self {
        let px = |v: i32| (v as f32 * s).round() as i32;
        rect(
            px(self.x),
            px(self.y),
            px(self.right()) - px(self.x),
            px(self.bottom()) - px(self.y),
        )
    }
}
#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color,
    pub paper: Color,
    pub ink: Color,
    pub mute: Color,
    pub edge: Color,
    pub mat: Color,
    pub brand: Color,
    pub tint: Color,
    pub on: Color,
    pub good: Color,
    pub bad: Color,
    pub warn: Color,
    pub focus: Color,
}
pub fn blend(a: Color, b: Color, t: u32) -> Color {
    let mix = |n: u32| ((((a >> n) & 255) * (100 - t) + ((b >> n) & 255) * t) / 100) << n;
    mix(16) | mix(8) | mix(0)
}
pub fn colors(theme: usize, accent: usize) -> Palette {
    if theme == 1 {
        let brand = [0xaebaff, 0x69e3c2, 0xffa9d5, 0xffb080][accent];
        Palette {
            bg: 0x15171e,
            paper: 0x22252f,
            ink: 0xf7f7fb,
            mute: 0xbdc3d0,
            edge: 0x454b5b,
            mat: 0x111319,
            brand,
            tint: blend(0x22252f, brand, 16),
            on: 0x13161f,
            good: 0x6ae2bb,
            bad: 0xff9f99,
            warn: 0xffca84,
            focus: 0xf1d169,
        }
    } else {
        let brand = [0x394dda, 0x006e62, 0x9e2561, 0x984018][accent];
        Palette {
            bg: 0xf3f5fa,
            paper: 0xffffff,
            ink: 0x192036,
            mute: 0x505d74,
            edge: 0xd5dae6,
            mat: 0xe8ebf1,
            brand,
            tint: blend(0xffffff, brand, 10),
            on: 0xffffff,
            good: 0x006b51,
            bad: 0xa82829,
            warn: 0x91500c,
            focus: 0x2140b8,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Face {
    Regular,
    Primary,
    Selected,
    Dropdown,
    Flat,
    Toggle(bool),
    Swatch(Color),
    Edit,
    Label,
}
#[derive(Clone)]
pub struct Node {
    pub id: Id,
    pub r: Rect,
    pub face: Face,
    pub text: String,
    pub name: String,
    pub enabled: bool,
    pub size: i32,
    pub color: Color,
    pub bg: Color,
}
impl Node {
    pub fn interactive(&self) -> bool {
        self.enabled && self.face != Face::Label
    }
}
#[derive(Clone, Copy, PartialEq)]
pub enum Picture {
    Thumbnail,
    Source,
    Output,
}
pub enum Draw {
    Box(Rect, Color, Color, i32),
    Label(Rect, String, Color, i32, bool, u32),
    Tick(Rect, Color, Color),
    Image(Rect, Picture),
    Selection(Rect, Rect, Color),
}
#[derive(Default)]
pub struct Scene {
    pub draws: Vec<Draw>,
    pub nodes: Vec<Node>,
    pub total: i32,
    pub offset: i32,
}
pub const LEFT: u32 = 0;
pub const CENTER: u32 = 1;
pub const RIGHT: u32 = 2;
pub const WRAP: u32 = 4;
impl Scene {
    pub(crate) fn panel(&mut self, r: Rect, c: Color, b: Color, radius: i32) {
        self.draws.push(Draw::Box(r, c, b, radius))
    }
    pub(crate) fn text(
        &mut self,
        r: Rect,
        t: impl Into<String>,
        color: Color,
        size: i32,
        bold: bool,
        align: u32,
    ) {
        self.draws
            .push(Draw::Label(r, t.into(), color, size, bold, align))
    }
    pub(crate) fn label(&mut self, r: Rect, t: impl Into<String>, c: Color) {
        self.text(r, t, c, 14, false, LEFT)
    }
    fn control(
        &mut self,
        id: Id,
        r: Rect,
        t: impl Into<String>,
        face: Face,
        enabled: bool,
    ) -> &mut Node {
        let text = t.into();
        let name = text.clone();
        self.nodes.push(Node {
            id,
            r,
            face,
            text,
            name,
            enabled,
            size: 14,
            color: 0,
            bg: 0,
        });
        self.nodes.last_mut().unwrap()
    }
    pub(crate) fn button(
        &mut self,
        id: Id,
        r: Rect,
        t: impl Into<String>,
        face: Face,
    ) -> &mut Node {
        self.control(id, r, t, face, true)
    }
    fn static_text(
        &mut self,
        id: Id,
        r: Rect,
        t: impl Into<String>,
        c: Color,
        bg: Color,
        size: i32,
    ) {
        let n = self.control(id, r, t, Face::Label, true);
        n.color = c;
        n.bg = bg;
        n.size = size;
    }
    pub(crate) fn input(&mut self, id: Id, r: Rect, name: &str, size: i32, app: &App) {
        let p = app.palette();
        self.panel(r, p.paper, p.edge, 9);
        let h = size + 8;
        let n = self.button(
            id,
            rect(r.x + 11, r.y + (r.h - h) / 2 + 1, r.w - 22, h),
            name,
            Face::Edit,
        );
        n.size = size;
        n.bg = p.paper;
        n.color = p.ink;
    }
    pub fn node(&self, id: Id) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }
    pub(crate) fn select(&mut self, id: Id, r: Rect, t: &str, selected: bool) {
        self.button(
            id,
            r,
            t,
            if selected {
                Face::Selected
            } else {
                Face::Regular
            },
        );
    }
    pub fn build(app: &App, w: i32, h: i32) -> Self {
        let mut ui = Self::default();
        let p = app.palette();
        if app.page == Page::Editor {
            ui.editor_page(app, w, h)
        } else if app.page != Page::Main {
            ui.sheet(app, w, h);
        } else if app.quick {
            ui.quick(app, w, h)
        } else {
            ui.full(app, w, h)
        }
        if app.session.stage == Stage::Saving {
            for node in &mut ui.nodes {
                node.enabled = false
            }
        }
        ui.offset = app.scroll.clamp(0, (ui.total - h).max(0));
        if ui.total > h {
            let vh = h * h / ui.total;
            let sy = (h - vh) * ui.offset / (ui.total - h);
            ui.panel(rect(w - 5, ui.offset + sy, 4, vh), p.mute, p.mute, 2)
        }
        ui
    }
    fn quick(&mut self, app: &App, w: i32, h: i32) {
        let p = app.palette();
        let c = w.min(620);
        let x = (w - c) / 2 + 20;
        let bw = c - 40;
        let top = 16;
        let pic = rect(x, top, 60, 52);
        let name = app.filename();
        self.panel(pic, p.mat, p.mat, 8);
        if app.session.photo.is_some() {
            self.draws
                .push(Draw::Image(pic.inset(3), Picture::Thumbnail))
        } else {
            self.draws
                .push(Draw::Tick(rect(x + 12, top + 8, 36, 36), p.brand, p.on))
        }
        self.static_text(
            SOURCE,
            rect(x + 72, top + 1, bw - 175, 24),
            name,
            p.ink,
            p.paper,
            16,
        );
        self.label(
            rect(x + 72, top + 24, bw - 171, 24),
            app.source_info(),
            p.mute,
        );
        self.button(
            MODE,
            rect(x + bw - 93, top + 8, 93, 36),
            "Inspect",
            Face::Regular,
        )
        .name = "Inspect full preview".into();
        self.panel(rect(x, 84, bw, 1), p.edge, p.edge, 0);
        let mut y = self.constraints(app, rect(x, 99, bw, 0), true);
        y = self.outcome(app, rect(x, y, bw, 0), true);
        let saved = app.session.stage == Stage::Saved;
        let y = self.update_button(app, x, y, bw);
        let foot = y.max(h - if saved { 105 } else { 62 });
        self.actions(app, rect(x, foot, bw, 44), true);
        self.total = foot + if saved { 105 } else { 62 };
    }
    fn full(&mut self, app: &App, w: i32, h: i32) {
        let p = app.palette();
        let pad = 16;
        let compact = w < 762;
        self.draws
            .push(Draw::Tick(rect(pad + 2, 14, 31, 31), p.brand, p.on));
        self.text(rect(pad + 43, 9, 90, 40), "IMAGEIN", p.ink, 20, true, LEFT);
        self.button(
            OPEN,
            rect(pad + 139, 12, if compact { 76 } else { 125 }, 35),
            if compact { "Open…" } else { "Open image…" },
            Face::Regular,
        )
        .name = "Open image".into();
        if !compact {
            self.button(
                EXPLORER,
                rect(w - 392, 12, 139, 35),
                "File Explorer",
                Face::Regular,
            );
            self.button(
                APPEARANCE,
                rect(w - 244, 12, 124, 35),
                "Appearance",
                Face::Regular,
            );
            self.button(MODE, rect(w - 111, 12, 95, 35), "Compact", Face::Regular);
        } else {
            self.button(
                APPEARANCE,
                rect(w - 207, 12, 111, 35),
                "Appearance",
                Face::Regular,
            );
            self.button(MODE, rect(w - 89, 12, 76, 35), "Quick", Face::Regular);
        }
        let rw = if compact {
            w - 32
        } else {
            (w * 34 / 100).clamp(335, 398)
        };
        let left_w = if compact { w - 32 } else { w - rw - 46 };
        let side_y = if compact { 438 } else { 60 };
        let right = rect(w - pad - rw, side_y, rw, (h - side_y - pad).max(506));
        let before = self.draws.len();
        let area = rect(right.x + 17, right.y + 16, rw - 34, 0);
        let mut y = self.constraints(app, area, false);
        y = self.outcome(app, rect(area.x, y, area.w, 0), false);
        let y = self.update_button(app, area.x, y, area.w);
        let ay = y.max(right.bottom() - 95);
        self.actions(app, rect(area.x, ay, area.w, 40), false);
        let bottom = ay + 95;
        self.draws.insert(
            before,
            Draw::Box(
                rect(right.x, right.y, rw, bottom - right.y),
                p.paper,
                p.edge,
                16,
            ),
        );
        self.total = bottom + pad;
        let left = rect(pad, 60, left_w, if compact { 325 } else { bottom - 60 });
        self.panel(left, p.paper, p.edge, 16);
        if app.session.photo.is_none() {
            self.empty(app, left)
        } else {
            self.proof(app, left)
        }
        if compact {
            self.button(
                EXPLORER,
                rect(left.x + 10, side_y - 48, 135, 32),
                "File Explorer",
                Face::Regular,
            );
        }
    }
    fn empty(&mut self, app: &App, r: Rect) {
        let p = app.palette();
        self.panel(r.inset(13), p.mat, p.mat, 10);
        let cx = r.x + r.w / 2;
        let cy = r.y + r.h / 2;
        self.panel(rect(cx - 34, cy - 110, 85, 78), p.tint, p.edge, 10);
        self.panel(rect(cx - 49, cy - 100, 83, 78), p.paper, p.edge, 10);
        self.draws
            .push(Draw::Tick(rect(cx - 16, cy - 78, 37, 37), p.brand, p.on));
        let title = match app.session.stage {
            Stage::Reading => "Opening picture…",
            Stage::Error => "Try another picture",
            _ => "Drop a picture here",
        };
        self.text(
            rect(r.x + 14, cy - 6, r.w - 28, 40),
            title,
            p.ink,
            24,
            true,
            CENTER,
        );
        self.text(
            rect(r.x + 12, cy + 36, r.w - 24, 28),
            "One still JPG, PNG or WebP",
            p.mute,
            15,
            false,
            CENTER,
        );
        self.button(
            RETRY,
            rect(cx - 69, cy + 82, 138, 40),
            "Choose image…",
            Face::Primary,
        );
    }
    fn proof(&mut self, app: &App, r: Rect) {
        let p = app.palette();
        let src = app.session.photo.as_ref().unwrap();
        let copy = app.session.proof.as_ref();
        let x = r.x + 14;
        let w = r.w - 28;
        self.static_text(
            SOURCE,
            rect(x + 2, r.y + 13, w - 4, 24),
            app.filename(),
            p.ink,
            p.paper,
            16,
        );
        self.label(rect(x + 2, r.y + 38, w - 4, 20), app.source_info(), p.mute);
        let mat = rect(x, r.y + 68, w, r.h - 132);
        self.panel(mat, p.mat, p.mat, 10);
        let show_two = app.compare && app.zoom != Zoom::Source && !app.session.awaiting_edit();
        let half = if show_two { mat.w / 2 } else { mat.w };
        let image = rect(mat.x + 8, mat.y + 33, half - 16, mat.h - 42);
        if show_two {
            let source_label = if app.geometry == Default::default()
                && copy.is_some_and(|c| src.pixels.dims() != c.pixels.dims())
            {
                "Original · matched"
            } else {
                "Original"
            };
            self.text(
                rect(mat.x, mat.y + 2, half, 28),
                source_label,
                p.mute,
                13,
                true,
                CENTER,
            );
            let label = match copy {
                Some(c) if c.original => "Original file".into(),
                Some(c) => format!("{} copy", c.format.name()),
                None => "Copy".into(),
            };
            self.text(
                rect(mat.x + half, mat.y + 2, half, 28),
                label,
                p.mute,
                13,
                true,
                CENTER,
            );
            self.panel(rect(mat.x + half, mat.y, 1, mat.h), p.edge, p.edge, 0);
            self.draws.push(Draw::Image(image, Picture::Source));
            let second = rect(image.x + half, image.y, image.w, image.h);
            if copy.is_some() {
                self.draws.push(Draw::Image(second, Picture::Output));
            } else {
                self.text(
                    second,
                    if app.session.error.is_some() {
                        "No copy"
                    } else {
                        "Checking…"
                    },
                    p.mute,
                    14,
                    false,
                    CENTER,
                )
            }
        } else {
            let output = copy.is_some() && app.zoom != Zoom::Source;
            let label = if app.zoom == Zoom::Source {
                "Original · native pixels".into()
            } else if output && !copy.unwrap().original {
                format!("{} copy", copy.unwrap().format.name())
            } else {
                "Original".into()
            };
            self.text(
                rect(mat.x, mat.y + 2, mat.w, 28),
                label,
                p.mute,
                13,
                true,
                CENTER,
            );
            self.draws.push(Draw::Image(
                image,
                if output {
                    Picture::Output
                } else {
                    Picture::Source
                },
            ));
        }
        let y = r.bottom() - 50;
        if w < 318 {
            let width = (w - 12) / 4;
            self.select(
                COMPARE,
                rect(x, y, width + 14, 35),
                "Compare",
                app.compare && app.zoom != Zoom::Source,
            );
            self.select(
                FIT,
                rect(x + width + 18, y, width - 16, 35),
                "Fit",
                app.zoom == Zoom::Fit,
            );
            self.select(
                ACTUAL,
                rect(x + width * 2 + 6, y, width, 35),
                "100%",
                app.zoom == Zoom::Copy,
            );
            self.select(
                NATIVE,
                rect(x + width * 3 + 10, y, width + 2, 35),
                "Source",
                app.zoom == Zoom::Source,
            );
            return;
        }
        let btn = if w < 395 { 78 } else { 92 };
        self.select(
            COMPARE,
            rect(x, y, btn, 35),
            "Compare",
            app.compare && app.zoom != Zoom::Source,
        );
        if w > 470 {
            self.text(
                rect(x + btn + 5, y, w - btn - 248, 35),
                if app.zoom == Zoom::Fit {
                    "Click for detail"
                } else {
                    "Drag to pan"
                },
                p.mute,
                13,
                false,
                CENTER,
            )
        }
        self.select(
            FIT,
            rect(x + w - 229, y, 48, 35),
            "Fit",
            app.zoom == Zoom::Fit,
        );
        self.select(
            ACTUAL,
            rect(x + w - 175, y, 63, 35),
            "100%",
            app.zoom == Zoom::Copy,
        );
        self.select(
            NATIVE,
            rect(x + w - 106, y, 106, 35),
            "Source 1:1",
            app.zoom == Zoom::Source,
        );
    }
    fn constraints(&mut self, app: &App, a: Rect, quick: bool) -> i32 {
        let p = app.palette();
        let (x, y, w) = (a.x, a.y, a.w);
        let request = app.session.request.as_ref().ok();
        let max = app.limit_bytes();
        self.static_text(
            MAX_LABEL,
            rect(x, y, 140, 23),
            "Maximum size",
            p.ink,
            p.paper,
            15,
        );
        self.text(
            rect(x + 136, y, w - 136, 21),
            max.map_or(
                if app.fields[&MAX].trim().is_empty() {
                    "Optional"
                } else {
                    "Check the limit"
                }
                .into(),
                |n| format!("Under {} bytes", number(n)),
            ),
            p.mute,
            13,
            false,
            RIGHT,
        );
        let field = if quick { w * 46 / 100 } else { w };
        self.input(
            MAX,
            rect(x, y + 29, field - 71, 48),
            "Maximum size",
            23,
            app,
        );
        self.button(
            UNIT,
            rect(x + field - 65, y + 29, 65, 48),
            if app.unit == Unit::Kb { "KB" } else { "MB" },
            Face::Dropdown,
        )
        .name = format!("Unit, {}", app.unit_name());
        let (px, py, pw, ph) = if quick {
            (x + field + 12, y + 29, w - field - 12, 48)
        } else {
            (x, y + 86, w, 35)
        };
        for (i, value) in PRESETS.iter().enumerate() {
            let left = (pw + 5) * i as i32 / 4;
            let right = (pw + 5) * (i + 1) as i32 / 4 - 5;
            let selected = max == Some(value * 1000);
            let n = self.button(
                PRESET + i as Id,
                rect(px + left, py, right - left, ph),
                format!("{value} KB"),
                if selected {
                    Face::Selected
                } else {
                    Face::Regular
                },
            );
            n.size = if quick { 12 } else { 14 };
            n.name = format!("{value} KB{}", if selected { ", selected" } else { "" });
        }
        let y = py + ph + 13;
        let detail_w = 0;
        let half = (w - detail_w - 10) / 2;
        let second = x + half + 10;
        self.label(rect(x, y, half, 21), "Export format", p.mute);
        self.label(
            rect(second, y, half, 21),
            if app.format == Some(Format::Png) {
                "Color"
            } else {
                "Quality"
            },
            p.mute,
        );
        let fmt = app.format.map_or("Auto", Format::name);
        self.button(FORMAT, rect(x, y + 26, half, 39), fmt, Face::Dropdown)
            .name = format!("Export format, {fmt}");
        let custom = app.quality == 3 && app.format != Some(Format::Png);
        let quality = app.quality_label();
        let qw = if custom { half - 60 } else { half };
        self.control(
            QUALITY,
            rect(second, y + 26, qw, 39),
            quality,
            Face::Dropdown,
            app.format != Some(Format::Png),
        )
        .name = format!("Quality, {quality}");
        if custom {
            self.input(
                CUSTOM,
                rect(second + qw + 4, y + 26, 56, 39),
                "Custom quality from 1 to 100",
                15,
                app,
            );
        }
        let mut end = y + 76;
        self.button(
            crate::editor::OPEN,
            rect(x, end, half, 34),
            if app.geometry == Default::default() {
                "Crop & exact size"
            } else {
                "Edit crop / size •"
            },
            Face::Regular,
        )
        .enabled = app.session.photo.is_some();
        self.button(
            DETAILS,
            rect(second, end, half, 34),
            if app.has_options() {
                "Fit & options •"
            } else {
                "Fit & options"
            },
            Face::Regular,
        );
        end += 42;
        if app.format == Some(Format::Png)
            && app.geometry.exact.is_none()
            && !app.keep
            && max.is_some()
        {
            self.button(
                SHRINK,
                rect(x, end, w, 34),
                "Allow smaller PNG dimensions",
                Face::Toggle(app.shrink),
            );
            end += 41;
        }
        if !app.fields[&WIDTH].is_empty() || !app.fields[&HEIGHT].is_empty() {
            let bound = |i| {
                if app.fields[&i].is_empty() {
                    "–"
                } else {
                    &app.fields[&i]
                }
            };
            self.button(
                CLEAR_BOUNDS,
                rect(x, end, w, 32),
                format!(
                    "Fit within {} × {} px   ·   Clear",
                    bound(WIDTH),
                    bound(HEIGHT)
                ),
                Face::Flat,
            );
            end += 36;
        }
        if app.needs_white() {
            self.button(
                WHITE,
                rect(x, end, w, 36),
                "Use a white JPEG background",
                Face::Toggle(app.white),
            );
            end += 45;
        }
        if (app.keep || app.fresh) && request.is_some() {
            self.label(rect(x, end, w, 21), app.option_summary(), p.mute);
            end += 24;
        }
        end
    }
    fn outcome(&mut self, app: &App, a: Rect, quick: bool) -> i32 {
        let p = app.palette();
        let s = &app.session;
        let (x, y, w) = (a.x, a.y, a.w);
        let result = matches!(s.stage, Stage::Ready | Stage::Saved | Stage::Saving);
        let extra = s.proof.as_ref().map_or(0, |proof| {
            let c = proof.changes;
            if c.reduced_depth || c.profile_removed || proof.exceeds_input_limit() || c.flattened {
                36
            } else {
                0
            }
        });
        let height = if result { 136 + extra } else { 113 };
        self.panel(
            rect(x, y, w, height),
            if result { p.tint } else { p.bg },
            if result { p.tint } else { p.bg },
            11,
        );
        let b = rect(x + 13, y + 9, w - 26, height - 18);
        let bg = if result { p.tint } else { p.bg };
        if let (Some(src), Some(copy)) = (&s.photo, &s.proof) {
            let original = copy.original;
            let (sw, sh) = src.pixels.dims();
            let (ow, oh) = copy.pixels.dims();
            let smaller = (sw, sh) != (ow, oh);
            let headline = match s.stage {
                Stage::Saving => "Verifying…",
                Stage::Saved if original => "Original ready",
                Stage::Saved => "Saved and verified",
                _ if original && copy.request.uncapped => "Original ready",
                _ if original => "Already fits",
                _ if copy.request.uncapped => "Copy ready",
                _ => "Under the limit",
            };
            self.draws
                .push(Draw::Tick(rect(b.x, b.y + 3, 18, 18), p.good, p.paper));
            self.text(
                rect(b.x + 24, b.y, 151, 23),
                headline,
                p.good,
                15,
                true,
                LEFT,
            );
            let setting = if original {
                copy.format.name().to_string()
            } else {
                format!("{} · {}", copy.format.name(), copy.setting())
            };
            self.text(
                rect(b.x + 148, b.y, b.w - 148, 23),
                setting,
                p.mute,
                13,
                false,
                RIGHT,
            );
            let bytes = if quick && !original {
                format!("{} → {} bytes", number(src.size), number(copy.size))
            } else {
                format!("{} bytes", number(copy.size))
            };
            self.static_text(
                RESULT,
                rect(b.x, b.y + 26, b.w, 31),
                bytes,
                p.ink,
                bg,
                if quick { 20 } else { 23 },
            );
            let dim = if smaller {
                format!("{sw} × {sh} → {ow} × {oh} px")
            } else {
                format!("{ow} × {oh} px   ·   Original dimensions")
            };
            let c = copy.changes;
            let mut notes = Vec::new();
            if original {
                notes.push("No write. Original metadata stays.")
            }
            if c.selected_crop {
                notes.push("Cropped.")
            }
            if c.padded {
                notes.push("Padded.")
            }
            if c.resized {
                notes.push("Resized.")
            }
            if c.flattened {
                notes.push("White background.")
            }
            if c.reduced_depth {
                notes.push("8-bit color.")
            }
            if c.profile_removed {
                notes.push("Color profile removed.")
            }
            if copy.exceeds_input_limit() {
                notes.push("Over 64 MiB. Cannot reopen.")
            }
            if matches!(copy.encoding, imagein::Encoding::Palette(_)) {
                notes.push("Fewer colors. Check small text.")
            }
            if app.quality != 0 && c.resized {
                notes.push("High Q can mean fewer pixels.")
            }
            if notes.is_empty() {
                notes.push(if copy.size > src.size {
                    "Larger than original."
                } else {
                    "Original stays unchanged."
                })
            }
            let note = notes.join(" ");
            self.text(
                rect(b.x, b.y + 59, b.w, 21),
                dim,
                if smaller { p.warn } else { p.ink },
                13,
                smaller,
                LEFT,
            );
            self.text(
                rect(b.x, b.y + 82, b.w, 39 + extra),
                note,
                p.mute,
                13,
                false,
                WRAP,
            )
        } else {
            let (title, body, bad) = match s.stage {
                Stage::Empty => (
                    "Ready for a picture",
                    if crate::updates::STORE {
                        "Your original stays untouched. Updates come from Microsoft Store."
                    } else {
                        "Your original stays untouched. Manage Start with Windows from the IMAGEIN tray menu."
                    },
                    false,
                ),
                _ if s
                    .error
                    .as_deref()
                    .is_some_and(|e| e.starts_with("PNG needs")) =>
                {
                    (
                        "PNG needs more room",
                        "No PNG fit at these dimensions. Allow smaller PNG dimensions, raise the limit or try WebP.",
                        true,
                    )
                }
                _ if s
                    .error
                    .as_deref()
                    .is_some_and(|e| e.starts_with("Too small"))
                    && app.thumbnail_size().is_some() =>
                {
                    (
                        "No clear copy found",
                        "Try a smaller thumbnail or raise the limit. The usual search stops at a 256 px long edge.",
                        true,
                    )
                }
                _ if s.error.is_some() => ("Check the request", s.error.as_deref().unwrap(), true),
                _ if s.awaiting_edit() => (
                    "Choose an edit",
                    "Enter a limit, choose a format or change the dimensions. Blank means no file-size target.",
                    false,
                ),
                _ if s.queued() => (
                    "Preparing to save…",
                    "The latest request will be verified first. Esc cancels.",
                    false,
                ),
                Stage::Reading => (
                    "Opening picture…",
                    "Reading dimensions and orientation.",
                    false,
                ),
                _ => (
                    "Preparing a copy…",
                    "Checking actual bytes before saving.",
                    false,
                ),
            };
            self.static_text(
                RESULT,
                rect(b.x, b.y + 3, b.w, 27),
                title,
                if bad { p.bad } else { p.ink },
                bg,
                17,
            );
            self.text(
                rect(b.x, b.y + 36, b.w, b.h - 33),
                body,
                p.mute,
                14,
                false,
                WRAP,
            );
        }
        let mut end = y + height + 14;
        if s.stage != Stage::Saved {
            let mut buttons = vec![];
            if app.quality != 0 && app.format != Some(Format::Png) {
                buttons.push((AUTO_Q, "Try Auto quality".to_owned()));
            }
            if let Some(error) = s.error.as_deref()
                && (error.starts_with("PNG needs") || error.starts_with("Too small"))
            {
                if error.starts_with("Too small")
                    && let Some(n) = app.thumbnail_size()
                {
                    buttons.push((THUMBNAIL, format!("Thumbnail · {n} px")))
                }
                if app.format == Some(Format::Png) {
                    buttons.push((TRY_WEBP, "Try WebP".into()));
                }
                buttons.push((RAISE, "Raise limit".into()));
            }
            for row in buttons.chunks(2) {
                let bw = if row.len() == 1 { w } else { (w - 8) / 2 };
                for (i, (id, label)) in row.iter().enumerate() {
                    self.button(
                        *id,
                        rect(x + i as i32 * (bw + 8), end - 6, bw, 33),
                        label,
                        Face::Regular,
                    )
                    .size = 13;
                }
                end += 40;
            }
        }
        if s.error.is_some() && s.proof.is_some() || app.notice.is_some() {
            let msg = app.notice.as_deref().or(s.error.as_deref()).unwrap();
            self.text(
                rect(x, end - 5, w, 40),
                msg,
                if app.notice_ok { p.good } else { p.bad },
                14,
                false,
                WRAP,
            );
            end += 40;
        }
        end
    }
    fn actions(&mut self, app: &App, r: Rect, quick: bool) {
        let (x, y, w, h) = (r.x, r.y, r.w, r.h);
        let s = &app.session;
        if s.stage == Stage::Saved {
            let half = (w - 10) / 2;
            self.button(COPY, rect(x, y, half, h), "Copy path", Face::Regular);
            self.button(
                SHOW,
                rect(x + half + 10, y, half, h),
                "Show in folder",
                Face::Regular,
            );
            self.button(DONE, rect(x, y + h + 7, w, 36), "Done", Face::Primary);
            if quick {
                self.total = y + h + 62
            }
        } else {
            let original = s.proof.as_ref().is_some_and(|p| p.original);
            let text = if original {
                "Use original"
            } else if s.queued() {
                "Save queued"
            } else {
                "Save beside original"
            };
            let a = if quick {
                rect(x + w * 44 / 100 + 5, y, w - w * 44 / 100 - 5, h)
            } else {
                r
            };
            let b = if quick {
                rect(x, y, w * 44 / 100 - 5, h)
            } else {
                rect(x, y + h + 4, w, 35)
            };
            self.control(SAVE, a, text, Face::Primary, s.stage == Stage::Ready);
            if original {
                self.button(RESTART, b, "Create fresh copy", Face::Regular);
            } else if quick && s.photo.is_none() && s.stage != Stage::Reading {
                self.button(RETRY, b, "Open image…", Face::Regular);
            } else {
                self.control(
                    ELSEWHERE,
                    b,
                    "Save elsewhere…",
                    if quick { Face::Regular } else { Face::Flat },
                    s.stage == Stage::Ready,
                );
            }
        }
    }
    fn update_button(&mut self, app: &App, x: i32, y: i32, w: i32) -> i32 {
        if crate::updates::STORE {
            return y;
        }
        let u = &app.updates;
        let (caption, face) = if let Some(v) = &u.available {
            (format!("IMAGEIN {v} available"), Face::Selected)
        } else {
            (
                if u.offline {
                    "Updates · Offline"
                } else if app.quick {
                    "Check for updates…"
                } else if u.automatic {
                    "Updates · Daily via GitHub"
                } else {
                    "Updates · Manual only"
                }
                .into(),
                Face::Flat,
            )
        };
        self.button(UPDATES, rect(x, y, w, 30), caption, face).size = 13;
        y + 36
    }
    fn sheet(&mut self, app: &App, w: i32, h: i32) {
        let p = app.palette();
        let width = (w - 32).min(495);
        let x = (w - width) / 2;
        let card = rect(x, 14, width, 414);
        let paper = app.quick && app.theme != 2;
        if !paper {
            self.panel(card, p.paper, p.edge, 16);
        }
        let x = x + 18;
        let w = width - 36;
        let title = match app.page {
            Page::Appearance => "Appearance",
            Page::Updates => "Updates",
            Page::Explorer => "File Explorer",
            _ => "Details",
        };
        self.text(rect(x, 31, w, 32), title, p.ink, 23, true, LEFT);
        match app.page {
            Page::Details => {
                let half = (w - 12) / 2;
                self.static_text(
                    WIDTH_LABEL,
                    rect(x, 76, half, 22),
                    "Max width · px",
                    p.mute,
                    p.paper,
                    14,
                );
                self.input(
                    WIDTH,
                    rect(x, 102, half, 41),
                    "Maximum width in pixels",
                    16,
                    app,
                );
                self.static_text(
                    HEIGHT_LABEL,
                    rect(x + half + 12, 76, half, 22),
                    "Max height · px",
                    p.mute,
                    p.paper,
                    14,
                );
                self.input(
                    HEIGHT,
                    rect(x + half + 12, 102, half, 41),
                    "Maximum height in pixels",
                    16,
                    app,
                );
                self.label(
                    rect(x, 150, w, 22),
                    "Fit within these bounds. Leave blank to skip.",
                    p.mute,
                );
                self.button(
                    KEEP,
                    rect(x, 186, w, 39),
                    "Keep original dimensions",
                    Face::Toggle(app.keep),
                );
                self.button(
                    FRESH,
                    rect(x, 233, w, 39),
                    "Make a fresh copy even if it fits",
                    Face::Toggle(app.fresh),
                );
                self.label(
                    rect(x, 280, w, 39),
                    "For exact dimensions, use Crop & exact size.",
                    p.mute,
                );
                let msg = app.session.error.as_ref().map_or(
                    "Quality is an encoder setting. A higher number can mean fewer pixels.",
                    String::as_str,
                );
                self.text(
                    rect(x, 330, w, 42),
                    msg,
                    if app.session.error.is_some() {
                        p.bad
                    } else {
                        p.mute
                    },
                    14,
                    false,
                    WRAP,
                );
            }
            Page::Appearance => {
                self.label(rect(x, 76, w, 21), "Surface", p.mute);
                for (i, label) in THEMES.iter().enumerate() {
                    let l = (w + 9) * i as i32 / 3;
                    let r = (w + 9) * (i as i32 + 1) / 3 - 9;
                    self.select(
                        THEME + i as Id,
                        rect(x + l, 104, r - l, 40),
                        label,
                        i == app.theme,
                    )
                }
                self.label(rect(x, 164, w, 21), "Accent", p.mute);
                for (i, label) in ACCENTS.iter().enumerate() {
                    let l = (w + 8) * i as i32 / 4;
                    let r = (w + 8) * (i as i32 + 1) / 4 - 8;
                    self.button(
                        ACCENT + i as Id,
                        rect(x + l, 191, r - l, 40),
                        *label,
                        Face::Swatch(colors(app.theme, i).brand),
                    )
                    .name = format!(
                        "{}{}",
                        label,
                        if app.accent == i { ", selected" } else { "" }
                    );
                }
                self.panel(rect(x, 252, w, 73), p.tint, p.tint, 12);
                self.draws
                    .push(Draw::Tick(rect(x + 15, 272, 33, 33), p.brand, p.on));
                self.text(
                    rect(x + 60, 261, w - 73, 25),
                    "Under the limit",
                    p.brand,
                    16,
                    true,
                    LEFT,
                );
                self.label(rect(x + 60, 286, w - 73, 24), "Preview · No motion", p.mute);
                self.label(
                    rect(x, 337, w, 26),
                    if app.preference_error {
                        "Could not save this choice. Try again."
                    } else {
                        "New windows use your selections."
                    },
                    if app.preference_error { p.bad } else { p.mute },
                );
            }
            Page::Updates => {
                let u = &app.updates;
                let channel = if crate::updates::PREVIEW {
                    "Preview"
                } else {
                    "Stable"
                };
                self.label(
                    rect(x, 70, w, 24),
                    format!("IMAGEIN {}   ·   {channel}", crate::updates::CURRENT),
                    p.mute,
                );
                let status = if let Some(v) = &u.available {
                    format!("Version {v} available")
                } else if u.offline {
                    "Offline for this session".into()
                } else {
                    "GitHub releases".into()
                };
                self.text(rect(x, 102, w, 27), status, p.ink, 17, true, LEFT);
                if u.available.is_some() {
                    self.control(
                        RELEASE,
                        rect(x, 137, w, 36),
                        "View release on GitHub",
                        Face::Primary,
                        !u.offline,
                    );
                }
                self.control(
                    DAILY,
                    rect(x, 182, w, 35),
                    "Check automatically once a day",
                    Face::Toggle(u.automatic && !u.offline),
                    !u.offline,
                );
                self.text(rect(x,227,w,62),"Regular launches check GitHub. GitHub sees your IP. Photos and file paths stay local. Explorer uses cached notices. Downloads are manual.",p.mute,13,false,WRAP);
                self.control(
                    CHECK,
                    rect(x, 295, w, 37),
                    if u.busy() {
                        "Checking…"
                    } else {
                        "Check for updates"
                    },
                    Face::Regular,
                    !u.offline && !u.busy(),
                );
                self.label(rect(x, 339, w, 26), u.message, p.mute);
            }
            Page::Explorer if crate::updates::STORE => {
                self.text(rect(x,80,w,100),"Right-click a JPG, PNG or WebP and choose Resize with IMAGEIN… The Windows package manages this command.",p.ink,15,false,WRAP);
                self.text(rect(x,190,w,100),"Microsoft Store manages updates. This edition does not install a second shortcut or start a tray at sign-in.",p.mute,14,false,WRAP);
            }
            Page::Explorer => {
                self.text(rect(x,78,w,60),"Classic menu for JPG, PNG and WebP. Windows 11 shows this under Show more options. The first menu needs a separate package.",p.ink,15,false,WRAP);
                self.text(rect(x,146,w,97),"For this user only. IMAGEIN copies this build to Local App Data and adds a right-click command. Your default viewer stays the same. Add again to repair or update.",p.mute,14,false,WRAP);
                self.button(
                    ADD,
                    rect(x, 251, w, 42),
                    "Add classic command",
                    Face::Primary,
                );
                self.button(
                    REMOVE,
                    rect(x, 302, w, 42),
                    "Remove classic command",
                    Face::Regular,
                );
            }
            Page::Main | Page::Editor => {}
        }
        self.button(
            BACK,
            rect(x, 377, w, 39),
            if app.page == Page::Explorer {
                "Back"
            } else {
                "Done"
            },
            Face::Primary,
        );
        self.total = 442.max(h);
    }
}
pub fn number(n: usize) -> String {
    let mut s = String::new();
    for (i, c) in n.to_string().chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            s.insert(0, ',')
        }
        s.insert(0, c)
    }
    s
}
pub fn max_for(bytes: usize, u: Unit) -> String {
    display_limit(bytes, u)
}
