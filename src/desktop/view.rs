//! Device-independent layout. The native host creates named buttons and
//! standard edit controls from the interactive nodes in this scene.
use crate::{App, Page, Zoom, paint::Icon};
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
pub const JPG: Id = 130;
pub const PNG: Id = 131;
pub const WEBP: Id = 132;
pub const FORMATS: [Id; 4] = [FORMAT, JPG, PNG, WEBP];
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
pub(crate) fn segment(r: Rect, i: usize, count: usize) -> Rect {
    let l = r.x + 3 + (r.w - 6) * i as i32 / count as i32;
    let right = r.x + 3 + (r.w - 6) * (i + 1) as i32 / count as i32;
    rect(l, r.y + 3, right - l, r.h - 6)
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
impl Palette {
    pub(crate) fn track(self) -> Color {
        blend(self.paper, self.mute, 10)
    }
}
pub fn blend(a: Color, b: Color, t: u32) -> Color {
    let mix = |n: u32| ((((a >> n) & 255) * (100 - t) + ((b >> n) & 255) * t) / 100) << n;
    mix(16) | mix(8) | mix(0)
}
pub fn colors(theme: usize, accent: usize) -> Palette {
    if theme == 1 {
        let brand = [0xaebaff, 0x69e3c2, 0xffa9d5, 0xffb080][accent];
        Palette {
            bg: 0x111419,
            paper: 0x1c2027,
            ink: 0xf7f7fb,
            mute: 0xbdc3d0,
            edge: 0x353b46,
            mat: 0x101216,
            brand,
            tint: blend(0x1c2027, brand, 16),
            on: 0x13161f,
            good: 0x6ae2bb,
            bad: 0xff9f99,
            warn: 0xffca84,
            focus: brand,
        }
    } else {
        let brand = [0x4546d8, 0x006e62, 0x9e2561, 0x984018][accent];
        Palette {
            bg: 0xeff1f6,
            paper: 0xffffff,
            ink: 0x192036,
            mute: 0x576176,
            edge: 0xd5dae6,
            mat: 0xe8ebf0,
            brand,
            tint: blend(0xffffff, brand, 10),
            on: 0xffffff,
            good: 0x006b51,
            bad: 0xa82829,
            warn: 0x91500c,
            focus: brand,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Face {
    Regular,
    Tool,
    Segment(bool),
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
    pub field: Option<Rect>,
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
    Artwork(Rect, Color),
    Symbol(Rect, Icon, Color, Color),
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
            field: None,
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
        n.field = Some(r);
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
        let width = (w - 28).min(580);
        let x = (w - width) / 2;
        self.panel(rect(x, 12, width, 68), p.paper, p.edge, 15);
        let thumb = rect(x + 10, 21, 54, 50);
        self.panel(thumb, p.mat, p.mat, 10);
        if app.session.photo.is_some() {
            self.draws
                .push(Draw::Image(thumb.inset(3), Picture::Thumbnail));
        } else {
            self.draws
                .push(Draw::Tick(rect(x + 20, 29, 34, 34), p.brand, p.on));
        }
        let actions = if crate::updates::STORE { 102 } else { 194 };
        let available = width - 80 - actions;
        self.static_text(
            SOURCE,
            rect(x + 74, 24, available, 22),
            app.filename(),
            p.ink,
            p.paper,
            16,
        );
        self.text(
            rect(x + 74, 46, available, 22),
            match &app.session.photo {
                Some(photo) if available < 198 || photo.size >= 1_000_000 => format!(
                    "{} × {}  ·  {} KB",
                    photo.pixels.width,
                    photo.pixels.height,
                    number(photo.size.div_ceil(1000))
                ),
                _ => app.source_info(),
            },
            p.mute,
            12,
            false,
            LEFT,
        );
        self.updates(app, rect(x + width - 194, 29, 90, 34));
        self.button(
            MODE,
            rect(x + width - 100, 29, 89, 34),
            "Inspect",
            Face::Regular,
        )
        .name = "Inspect full preview".into();

        let inner = rect(x + 15, 103, width - 30, 0);
        let pos = self.draws.len();
        let y = self.constraints(app, inner, true);
        self.draws.insert(
            pos,
            Draw::Box(rect(x, 90, width, y - 90 + 5), p.paper, p.edge, 15),
        );
        let y = self.outcome(app, rect(x, y + 15, width, 0), true);
        let footer = if app.session.stage == Stage::Saved {
            104
        } else {
            56
        };
        let foot = y.max(h - footer);
        self.actions(app, rect(x, foot, width, 42), true);
        self.total = foot + footer;
    }
    fn toolbar(&mut self, app: &App, w: i32, narrow: bool, photo: bool, pad: i32) {
        let p = app.palette();
        self.panel(rect(0, 0, w, 57), p.paper, p.paper, 0);
        self.panel(rect(0, 56, w, 1), p.edge, p.edge, 0);
        self.draws
            .push(Draw::Tick(rect(18, 13, 30, 30), p.brand, p.on));
        self.text(rect(58, 10, 91, 36), "IMAGEIN", p.ink, 19, true, LEFT);
        if photo {
            self.button(
                OPEN,
                rect(
                    150,
                    11,
                    if narrow {
                        76
                    } else if w < 790 {
                        98
                    } else {
                        135
                    },
                    34,
                ),
                if w < 790 { "Open…" } else { "Open image…" },
                Face::Regular,
            )
            .name = "Open image".into();
        }
        let mut right = w - pad;
        let mut tool = |length: i32| {
            right -= length + 4;
            rect(right + 4, 11, length, 34)
        };
        let mode = tool(if narrow { 85 } else { 107 });
        let appearance = tool(if narrow { 107 } else { 123 });
        if !narrow {
            let explorer = tool(120);
            let update = tool(104);
            self.updates(app, update);
            self.button(EXPLORER, explorer, "File Explorer", Face::Tool);
        }
        self.button(APPEARANCE, appearance, "Appearance", Face::Tool);
        self.button(MODE, mode, "Compact", Face::Regular);
    }
    fn full(&mut self, app: &App, w: i32, h: i32) {
        let p = app.palette();
        let narrow = w < 762;
        let pad = 16;
        let photo = app.session.photo.is_some();
        self.toolbar(app, w, narrow, photo, pad);
        let top = 71;
        let side_w = if narrow {
            w - 2 * pad
        } else {
            (w * 36 / 100).clamp(348, 406)
        };
        let left_w = if narrow {
            w - 2 * pad
        } else {
            w - side_w - pad * 2 - 14
        };
        let side_y = if narrow { top + 378 } else { top };
        let area = rect(w - pad - side_w + 17, side_y + 16, side_w - 34, 0);
        let before = self.draws.len();
        let y = self.constraints(app, area, false);
        let mut end = self.outcome(app, rect(area.x, y + 6, area.w, 0), false);
        let base = h - pad;
        if photo {
            let footer = if app.session.stage == Stage::Saved {
                106
            } else {
                96
            };
            let ay = end.max(base - footer);
            self.actions(app, rect(area.x, ay, area.w, 42), false);
            end = ay + footer;
        } else {
            if app.startup_owner && app.session.stage == Stage::Empty {
                self.text(
                    rect(area.x, end, area.w, 38),
                    "Manage Start with Windows from the IMAGEIN tray menu.",
                    p.mute,
                    13,
                    false,
                    WRAP,
                );
                end += 48;
            }
            end = end.max(base);
        }
        self.draws.insert(
            before,
            Draw::Box(
                rect(w - pad - side_w, side_y, side_w, end - side_y),
                p.paper,
                p.edge,
                16,
            ),
        );
        self.total = end + pad;
        let left = rect(pad, top, left_w, if narrow { 364 } else { end - top });
        self.panel(left, p.paper, p.edge, 16);
        if photo {
            self.proof(app, left, narrow)
        } else {
            self.empty(app, left, narrow)
        }
        if narrow {
            let y = left.bottom() - 41;
            self.updates(app, rect(left.x + 10, y, 118, 33));
            self.button(
                EXPLORER,
                rect(left.right() - 141, y, 130, 33),
                "File Explorer",
                Face::Tool,
            );
        }
    }
    fn empty(&mut self, app: &App, r: Rect, narrow: bool) {
        let p = app.palette();
        let inset = rect(
            r.x + 12,
            r.y + 12,
            r.w - 24,
            r.h - if narrow { 60 } else { 24 },
        );
        let mat = blend(p.paper, p.brand, if app.theme == 1 { 5 } else { 4 });
        self.panel(inset, mat, mat, 12);
        let cx = r.x + r.w / 2;
        let cy = inset.y + inset.h / 2;
        self.draws
            .push(Draw::Artwork(rect(cx - 80, cy - 126, 160, 110), mat));
        let title = match app.session.stage {
            Stage::Reading => "Opening image…",
            Stage::Error => "Try another image",
            _ => "Drop an image here",
        };
        self.text(
            rect(r.x + 14, cy - 8, r.w - 28, 40),
            title,
            p.ink,
            23,
            true,
            CENTER,
        );
        self.text(
            rect(r.x + 12, cy + 33, r.w - 24, 24),
            "One JPG, PNG or WebP at a time",
            p.mute,
            14,
            false,
            CENTER,
        );
        self.button(
            OPEN,
            rect(cx - 82, cy + 78, 164, 42),
            "Open image…",
            Face::Primary,
        );
    }
    fn proof(&mut self, app: &App, r: Rect, narrow: bool) {
        let p = app.palette();
        let src = app.session.photo.as_ref().unwrap();
        let copy = app.session.proof.as_ref();
        let x = r.x + 14;
        let w = r.w - 28;
        self.static_text(
            SOURCE,
            rect(x + 36, r.y + 11, w - 38, 22),
            app.filename(),
            p.ink,
            p.paper,
            16,
        );
        self.draws.push(Draw::Symbol(
            rect(x + 3, r.y + 19, 23, 23),
            Icon::Image,
            p.brand,
            p.paper,
        ));
        self.text(
            rect(x + 36, r.y + 32, w - 38, 21),
            app.source_info(),
            p.mute,
            13,
            false,
            LEFT,
        );
        let footer = if narrow { 103 } else { 61 };
        let mat = rect(x, r.y + 63, w, r.h - 63 - footer);
        self.panel(mat, p.mat, p.mat, 10);
        let show_two = app.comparing();
        let half = if show_two { mat.w / 2 } else { mat.w };
        let image = rect(mat.x + 8, mat.y + 33, half - 16, mat.h - 42);
        if show_two {
            let source_label = if app.geometry == Default::default()
                && copy.is_some_and(|c| src.pixels.dims() != c.pixels.dims())
            {
                "Source · matched"
            } else {
                "Source"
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
                Some(c) => format!("Output  ·  {}", c.format.name()),
                None => "Output".into(),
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
                "Source · native pixels".into()
            } else if output && !copy.unwrap().original {
                format!("Output  ·  {}", copy.unwrap().format.name())
            } else {
                "Source".into()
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
        let y = mat.bottom() + 12;
        let btn = if w < 342 { 83 } else { 109 };
        let compare = self.control(
            COMPARE,
            rect(x, y, btn, 36),
            "Compare",
            if show_two {
                Face::Selected
            } else {
                Face::Regular
            },
            !app.session.awaiting_edit(),
        );
        if show_two {
            compare.name = "Compare, selected".into()
        }
        let zoom_w = (w - btn - 8).min(226);
        let zoom = rect(x + w - zoom_w, y, zoom_w, 36);
        if w > 470 {
            self.text(
                rect(x + btn + 5, y, w - btn - zoom_w - 10, 36),
                if app.zoom != Zoom::Fit {
                    "Drag to pan"
                } else if w > 484 {
                    "Click image to zoom"
                } else {
                    "Click to zoom"
                },
                p.mute,
                13,
                false,
                CENTER,
            );
        }
        self.panel(zoom, p.track(), p.track(), 10);
        let wide = zoom_w >= 204;
        let third = if wide { 94 } else { zoom_w * 36 / 100 };
        let first = (zoom_w - third - 6) * 43 / 100;
        for (id, offset, length, label, on) in [
            (FIT, 0, first, "Fit", app.zoom == Zoom::Fit),
            (
                ACTUAL,
                first,
                zoom_w - 6 - third - first,
                "100%",
                app.zoom == Zoom::Copy,
            ),
            (
                NATIVE,
                zoom_w - 6 - third,
                third,
                if wide { "Source 1:1" } else { "Source" },
                app.zoom == Zoom::Source,
            ),
        ] {
            let n = self.button(
                id,
                rect(zoom.x + 3 + offset, y + 3, length, 30),
                label,
                Face::Segment(on),
            );
            n.size = 13;
            n.name = format!(
                "{}{}",
                if id == NATIVE { "Source 1:1" } else { label },
                if on { ", selected" } else { "" }
            );
        }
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
        let field = if quick { (w * 40 / 100).max(162) } else { w };
        let fy = y + 27;
        self.input(MAX, rect(x, fy, field - 70, 44), "Maximum size", 21, app);
        self.button(
            UNIT,
            rect(x + field - 64, fy, 64, 44),
            app.unit_name(),
            Face::Dropdown,
        )
        .name = format!("Unit, {}", app.unit_name());
        let presets = if quick {
            rect(x + field + 10, fy, w - field - 10, 44)
        } else {
            rect(x, fy + 52, w, 36)
        };
        let track = p.track();
        self.panel(presets, track, track, 10);
        for (i, value) in PRESETS.iter().enumerate() {
            let selected = max == Some(value * 1000);
            let n = self.button(
                PRESET + i as Id,
                segment(presets, i, 4),
                format!("{value} KB"),
                Face::Segment(selected),
            );
            n.size = if quick { 12 } else { 13 };
            n.name = format!("{value} KB{}", if selected { ", selected" } else { "" });
        }
        let y = presets.bottom() + 14;
        let custom = app.quality == 3 && app.format != Some(Format::Png);
        let inline = quick && w >= 404;
        let fw = if inline {
            w - if custom { 157 } else { 131 }
        } else {
            w
        };
        self.text(rect(x, y, fw, 21), "Export format", p.ink, 14, true, LEFT);
        let formats = rect(x, y + 25, fw, 37);
        self.panel(formats, track, track, 10);
        let selected = app.format.map_or("Auto", Format::name);
        for (i, label) in ["Auto", "JPG", "PNG", "WebP"].iter().enumerate() {
            let on = selected == *label;
            let n = self.button(
                FORMATS[i],
                segment(formats, i, 4),
                *label,
                Face::Segment(on),
            );
            n.name = format!(
                "Export format, {label}{}",
                if on { ", selected" } else { "" }
            );
            n.size = 13;
        }
        let png = app.format == Some(Format::Png);
        let (qx, qy, qw) = if inline {
            (formats.right() + 12, formats.y, w - fw - 12)
        } else {
            (x + w - 132, formats.bottom() + 10, 132)
        };
        let label = if png { "Color" } else { "Quality" };
        let qr = if inline {
            rect(qx, y, qw, 21)
        } else {
            rect(x, qy, w - qw - 8, 37)
        };
        self.text(qr, label, p.ink, 14, true, LEFT);
        let q = app.quality_label();
        let menu_w = if custom { qw - 59 } else { qw };
        self.control(QUALITY, rect(qx, qy, menu_w, 37), q, Face::Dropdown, !png)
            .name = format!("{label}, {q}");
        if custom {
            self.input(
                CUSTOM,
                rect(qx + menu_w + 5, qy, 54, 37),
                "Custom quality from 1 to 100",
                15,
                app,
            );
        }
        let mut end = qy + 49;
        self.panel(rect(x, end, w, 1), p.edge, p.edge, 0);
        end += 6;
        let half = (w - 6) / 2;
        let crop = self.button(
            crate::editor::OPEN,
            rect(x, end, half, 36),
            if app.geometry == Default::default() {
                "Crop & exact size"
            } else {
                "Edit crop / size •"
            },
            Face::Tool,
        );
        crop.size = 13;
        crop.enabled = app.session.photo.is_some();
        self.button(
            DETAILS,
            rect(x + half + 6, end, w - half - 6, 36),
            if app.has_options() {
                "Fit & options •"
            } else {
                "Fit & options"
            },
            Face::Tool,
        )
        .size = 13;
        self.panel(rect(x + half + 2, end + 8, 1, 20), p.edge, p.edge, 0);
        end += 43;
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
        let height = if result {
            124 + extra
        } else if s.stage == Stage::Empty {
            106
        } else {
            113
        };
        let bg = if result {
            blend(p.paper, p.good, if app.theme == 1 { 10 } else { 7 })
        } else if s.error.is_some() {
            blend(p.paper, p.bad, 8)
        } else {
            blend(p.paper, p.brand, 6)
        };
        self.panel(rect(x, y, w, height), bg, bg, 13);
        let b = rect(x + 13, y + 10, w - 26, height - 18);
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
            let from = format!("{} bytes", number(src.size));
            let bytes = format!("{} bytes", number(copy.size));
            let source_w = if quick {
                if src.size >= 1_000_000 { 136 } else { 109 }
            } else if src.size >= 1_000_000 {
                116
            } else {
                96
            };
            if !original {
                self.text(
                    rect(b.x, b.y + 26, source_w, 29),
                    from,
                    p.mute,
                    if quick { 15 } else { 13 },
                    false,
                    LEFT,
                );
                self.draws.push(Draw::Symbol(
                    rect(b.x + source_w, b.y + 32, 17, 17),
                    Icon::Arrow,
                    p.good,
                    bg,
                ));
            }
            let shift = if original { 0 } else { source_w + 24 };
            let available = b.w - shift;
            let size = if quick || original {
                21
            } else if available < 165 && bytes.len() > 14 {
                16
            } else {
                18
            };
            self.static_text(
                RESULT,
                rect(b.x + shift, b.y + 27, available, 27),
                bytes,
                p.ink,
                bg,
                size,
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
                rect(b.x, b.y + 55, b.w, 21),
                dim,
                if smaller { p.warn } else { p.ink },
                13,
                smaller,
                LEFT,
            );
            self.text(
                rect(b.x, b.y + 78, b.w, 35 + extra),
                note,
                p.mute,
                13,
                false,
                WRAP,
            )
        } else {
            let (title, body, bad) = match s.stage {
                Stage::Empty => (
                    "Your image stays local",
                    if crate::updates::STORE {
                        "Your original stays untouched. Updates come from Microsoft Store."
                    } else {
                        "Resize and save a copy on this PC. Your original stays unchanged."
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
                    "Set a limit, choose a format or resize. Leave the limit blank for dimensions or format only.",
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
            let symbol = if bad {
                Icon::Alert
            } else if s.stage == Stage::Empty {
                Icon::Lock
            } else if s.awaiting_edit() {
                Icon::Info
            } else {
                Icon::Time
            };
            self.draws.push(Draw::Symbol(
                rect(b.x, b.y + 5, 20, 20),
                symbol,
                if bad { p.bad } else { p.brand },
                bg,
            ));
            self.static_text(
                RESULT,
                rect(b.x + 28, b.y + 4, b.w - 28, 26),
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
        let mut end = y + height + 13;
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
        if quick && s.photo.is_none() && s.stage != Stage::Reading {
            self.button(RETRY, r, "Open image…", Face::Primary);
            return;
        }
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
            } else {
                self.control(
                    ELSEWHERE,
                    b,
                    "Save elsewhere…",
                    if quick { Face::Regular } else { Face::Tool },
                    s.stage == Stage::Ready,
                );
            }
        }
    }
    fn updates(&mut self, app: &App, r: Rect) {
        if crate::updates::STORE {
            return;
        }
        let update = &app.updates;
        let n = self.button(
            UPDATES,
            r,
            if update.available.is_some() {
                "Update"
            } else {
                "Updates"
            },
            if update.available.is_some() {
                Face::Selected
            } else {
                Face::Tool
            },
        );
        if app.quick {
            n.size = 13;
        }
        n.name = if let Some(v) = &update.available {
            format!("IMAGEIN {v} available")
        } else if update.offline {
            "Updates, offline".into()
        } else if app.quick {
            "Check for updates".into()
        } else if update.automatic {
            "Updates, daily via GitHub".into()
        } else {
            "Updates, manual only".into()
        };
    }
    fn sheet(&mut self, app: &App, w: i32, h: i32) {
        let p = app.palette();
        let width = (w - 32).min(495);
        let x = (w - width) / 2;
        let card = rect(x, 14, width, 414);
        self.panel(card, p.paper, p.edge, 16);
        let x = x + 18;
        let w = width - 36;
        let (title, icon) = match app.page {
            Page::Appearance => ("Appearance", Icon::Palette),
            Page::Updates => ("Updates", Icon::Refresh),
            Page::Explorer => ("File Explorer", Icon::Folder),
            _ => ("Fit & options", Icon::Sliders),
        };
        self.panel(rect(x, 28, 36, 36), p.tint, p.tint, 10);
        self.draws
            .push(Draw::Symbol(rect(x + 7, 35, 22, 22), icon, p.brand, p.tint));
        self.text(rect(x + 47, 29, w - 47, 34), title, p.ink, 21, true, LEFT);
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
                        rect(x + l, 101, r - l, 101),
                        label,
                        i == app.theme,
                    )
                }
                self.label(rect(x, 217, w, 21), "Accent", p.mute);
                for (i, label) in ACCENTS.iter().enumerate() {
                    let l = (w + 8) * i as i32 / 4;
                    let r = (w + 8) * (i as i32 + 1) / 4 - 8;
                    self.button(
                        ACCENT + i as Id,
                        rect(x + l, 243, r - l, 40),
                        *label,
                        Face::Swatch(colors(app.theme, i).brand),
                    )
                    .name = format!(
                        "{}{}",
                        label,
                        if app.accent == i { ", selected" } else { "" }
                    );
                }
                self.panel(rect(x, 300, w, 1), p.edge, p.edge, 0);
                self.label(
                    rect(x, 318, w, 26),
                    if app.preference_error {
                        "Could not save this choice. Try again."
                    } else {
                        "Applies to this window and future sessions."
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
                self.text(rect(x, 337, w, 38), u.message, p.mute, 13, false, WRAP);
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
            if app.page == Page::Explorer {
                Face::Regular
            } else {
                Face::Primary
            },
        );
        // Center the settings surface while keeping its tab order and hit
        // targets aligned, including on short displays where it scrolls.
        let dy = ((h - 442) / 2).max(0);
        for draw in &mut self.draws {
            match draw {
                Draw::Box(r, ..) | Draw::Label(r, ..) | Draw::Symbol(r, ..) | Draw::Tick(r, ..) => {
                    r.y += dy
                }
                _ => unreachable!("settings contain no image viewport"),
            }
        }
        for n in &mut self.nodes {
            n.r.y += dy;
            if let Some(field) = &mut n.field {
                field.y += dy;
            }
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr::null_mut;

    #[test]
    fn compare_restores_the_second_pane_from_native_source() {
        let mut app = App::new(null_mut(), false, true);
        app.toggle_compare();
        assert!(!app.comparing());
        app.session.edit(Ok(imagein::Request::default()));
        app.toggle_compare();
        assert!(app.comparing());
        app.zoom = Zoom::Source;
        assert!(!app.comparing());
        app.toggle_compare();
        assert!(app.comparing() && app.zoom == Zoom::Copy);
        app.toggle_compare();
        assert!(!app.comparing());
    }

    #[test]
    fn toolbar_leaves_room_for_open_after_loading_a_file() {
        let app = App::new(null_mut(), false, true);
        for width in 450..=810 {
            let mut ui = Scene::default();
            ui.toolbar(&app, width, width < 762, true, 16);
            let open = ui.node(OPEN).unwrap().r;
            for other in ui.nodes.iter().filter(|n| n.id != OPEN) {
                assert!(
                    open.right() + 6 <= other.r.x,
                    "width {width}, target {}",
                    other.id
                );
            }
        }
    }

    #[test]
    fn editor_controls_keep_non_overlapping_targets_across_width_breakpoints() {
        let mut app = App::new(null_mut(), false, true);
        for w in [450, 454, 468, 506, 761, 762, 803, 804, 1050, 1370] {
            for quick in [false, true] {
                app.quick = quick;
                for page in [
                    Page::Main,
                    Page::Appearance,
                    Page::Explorer,
                    Page::Details,
                    Page::Updates,
                ] {
                    app.page = page;
                    app.quality = 3;
                    let ui = Scene::build(&app, w, 560);
                    if page == Page::Main {
                        assert!(ui.node(SAVE).is_none());
                        assert!(
                            ui.node(if quick { RETRY } else { OPEN })
                                .unwrap()
                                .interactive()
                        );
                        assert!(FORMATS.iter().all(|&id| ui.node(id).unwrap().interactive()));
                    }
                    for (index, n) in ui.nodes.iter().enumerate() {
                        let r = n.r;
                        assert!(
                            r.w > 0
                                && r.x >= 0
                                && r.right() <= w
                                && r.h > 0
                                && r.y >= 0
                                && r.bottom() <= ui.total,
                            "control {} at {w}",
                            n.id
                        );
                        for m in &ui.nodes[..index] {
                            let b = m.r;
                            assert_ne!(n.id, m.id);
                            assert!(
                                r.right() <= b.x
                                    || b.right() <= r.x
                                    || r.bottom() <= b.y
                                    || b.bottom() <= r.y,
                                "controls {} and {} at width {w}",
                                n.id,
                                m.id
                            );
                        }
                    }
                }
            }
        }
    }
}
