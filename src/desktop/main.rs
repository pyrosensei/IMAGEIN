#![windows_subsystem = "windows"]
//! IMAGEIN for Windows. The editor is disposable. The optional tray owns no image data.
mod appearance;
mod dialogs;
mod editor;
mod native;
mod paint;
#[cfg(feature = "qa")]
mod qa;
mod timing;
mod tray;
mod updates;
mod view;

use imagein::{
    Format, Request, Unit,
    jobs::{Session, Stage, one_path},
    parse_limit,
};
use paint::Painter;
use std::{cell::RefCell, collections::BTreeMap, path::PathBuf};
use view::*;
use windows_sys::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{PostMessageW, WM_APP},
};

fn wide(t: &str) -> Vec<u16> {
    t.encode_utf16().chain([0]).collect()
}
const READY: u32 = WM_APP + 1;
const REDRAW: u32 = WM_APP + 2;
const UPDATE_READY: u32 = WM_APP + 3;
#[derive(Clone, Copy, PartialEq, Debug)]
enum Page {
    Main,
    Appearance,
    Details,
    Explorer,
    Updates,
    Editor,
}
#[derive(Clone, Copy, PartialEq)]
enum Zoom {
    Fit,
    Copy,
    Source,
}

struct App {
    hwnd: HWND,
    session: Session,
    controls: BTreeMap<Id, HWND>,
    fields: BTreeMap<Id, String>,
    scene: Scene,
    painter: RefCell<Painter>,
    quick: bool,
    page: Page,
    editor: editor::Editor,
    geometry: imagein::Geometry,
    return_focus: Id,
    updates: updates::Updates,
    preferences: appearance::Preferences,
    preference_error: bool,
    theme: usize,
    accent: usize,
    scale: f32,
    scroll: i32,
    compare: bool,
    zoom: Zoom,
    center: (f64, f64),
    drag: Option<(i32, i32)>,
    unit: Unit,
    format: Option<Format>,
    quality: usize,
    white: bool,
    fresh: bool,
    keep: bool,
    shrink: bool,
    notice: Option<String>,
    notice_ok: bool,
    last_focus: Id,
    hover: Option<Id>,
    startup_owner: bool,
}
impl App {
    fn comparing(&self) -> bool {
        self.compare && self.zoom != Zoom::Source && !self.session.awaiting_edit()
    }

    fn toggle_compare(&mut self) {
        // Source 1:1 temporarily hides comparison. Toggle the visible mode.
        if self.session.awaiting_edit() {
            return;
        }
        self.compare = !self.comparing();
        if self.zoom == Zoom::Source {
            self.zoom = Zoom::Copy
        }
    }
    fn new(hwnd: HWND, quick: bool, offline: bool) -> Self {
        let target = hwnd as usize;
        let preferences = appearance::Preferences::current();
        let (theme, accent) = preferences.load();
        Self {
            hwnd,
            session: Session::waiting(move || unsafe {
                PostMessageW(target as HWND, READY, 0, 0);
            }),
            controls: BTreeMap::new(),
            fields: BTreeMap::from([
                (MAX, String::new()),
                (CUSTOM, "85".into()),
                (WIDTH, String::new()),
                (HEIGHT, String::new()),
            ]),
            scene: Scene::default(),
            painter: RefCell::new(Painter::default()),
            quick,
            page: Page::Main,
            editor: Default::default(),
            geometry: Default::default(),
            return_focus: MAX,
            updates: updates::Updates::new(offline),
            preferences,
            preference_error: false,
            theme,
            accent,
            scale: 1.,
            scroll: 0,
            compare: false,
            zoom: Zoom::Fit,
            center: (0.5, 0.5),
            drag: None,
            unit: Unit::Kb,
            format: None,
            quality: 0,
            white: false,
            fresh: false,
            keep: false,
            shrink: false,
            notice: None,
            notice_ok: false,
            last_focus: MAX,
            hover: None,
            startup_owner: false,
        }
    }
    fn palette(&self) -> Palette {
        colors(self.theme, self.accent)
    }
    fn filename(&self) -> String {
        self.session
            .path
            .as_deref()
            .and_then(|p| p.file_name())
            .map_or_else(
                || "IMAGEIN".to_owned(),
                |n| n.to_string_lossy().into_owned(),
            )
    }
    fn source_info(&self) -> String {
        if let Some(p) = &self.session.photo {
            format!(
                "{} × {} px   ·   {} bytes",
                p.pixels.width,
                p.pixels.height,
                number(p.size)
            )
        } else if self.session.stage == Stage::Reading {
            "Opening picture…".into()
        } else {
            "Local image sizing".into()
        }
    }
    fn unit_name(&self) -> &'static str {
        if self.unit == Unit::Mb { "MB" } else { "KB" }
    }
    fn quality_label(&self) -> &'static str {
        if self.format == Some(Format::Png) {
            "Auto"
        } else {
            ["Auto", "Q80", "Q90", "Q"][self.quality]
        }
    }
    fn needs_white(&self) -> bool {
        self.format == Some(Format::Jpg)
            && (self.white
                || self
                    .session
                    .error
                    .as_deref()
                    .is_some_and(|e| e.starts_with("JPEG needs")))
    }
    fn thumbnail_size(&self) -> Option<u32> {
        let r = self.request().ok()?;
        if r.keep || self.geometry.exact.is_some() || r.uncapped {
            return None;
        }
        let src = self.session.photo.as_ref()?;
        let (w, h) = self
            .geometry
            .crop
            .map_or(src.pixels.dims(), |c| (c.width, c.height));
        let (w, h) = r.bounds(w, h).ok()?;
        [200, 96, 64, 32]
            .into_iter()
            .find(|&v| v < w.max(h) && (self.format != Some(Format::Png) || v <= 64))
    }
    fn has_options(&self) -> bool {
        self.keep
            || self.fresh
            || !self.fields[&WIDTH].is_empty()
            || !self.fields[&HEIGHT].is_empty()
    }
    fn option_summary(&self) -> String {
        let mut items = vec![];
        if self.keep {
            items.push("Keep original dimensions")
        }
        if self.fresh {
            items.push("Fresh copy")
        }
        items.join("   ·   ")
    }
    fn limit_bytes(&self) -> Option<usize> {
        parse_limit(&self.fields[&MAX], self.unit).ok()
    }
    fn request(&self) -> Result<Request, String> {
        let uncapped = self.fields[&MAX].trim().is_empty();
        let ceiling = if uncapped {
            0
        } else {
            parse_limit(&self.fields[&MAX], self.unit)?
        };
        let numeric = |id: Id| -> Result<Option<u32>, String> {
            let text = self.fields[&id].trim();
            if text.is_empty() {
                return Ok(None);
            }
            if text.bytes().all(|c| c.is_ascii_digit())
                && let Ok(n @ 1..=99999) = text.parse::<u32>()
            {
                Ok(Some(n))
            } else {
                Err("Use whole pixels from 1 to 99,999, or leave blank.".into())
            }
        };
        let quality = if self.format == Some(Format::Png) {
            None
        } else {
            match self.quality {
                0 => None,
                1 => Some(80),
                2 => Some(90),
                _ => Some(
                    numeric(CUSTOM)
                        .ok()
                        .flatten()
                        .filter(|n| *n <= 100)
                        .ok_or("Choose a quality setting from 1 to 100.")?
                        as u8,
                ),
            }
        };
        let r = Request {
            uncapped,
            ceiling,
            quality,
            format: self.format,
            max_width: numeric(WIDTH)?,
            max_height: numeric(HEIGHT)?,
            keep: self.keep,
            fresh: self.fresh,
            white: self.white,
            shrink_png: self.shrink,
        };
        if let Some(p) = &self.session.photo {
            r.bounds(p.pixels.width, p.pixels.height)?;
        }
        Ok(r)
    }
    fn open(&mut self, path: Result<PathBuf, String>) {
        if self.page != Page::Main || self.session.stage == Stage::Saving {
            return;
        }
        self.white = false;
        self.notice = None;
        self.center = (0.5, 0.5);
        self.zoom = Zoom::Fit;
        self.painter.get_mut().clear();
        self.shrink = false;
        self.geometry = Default::default();
        self.drag = None;
        self.session.open(path);
        self.update_recipe();
        self.layout();
        self.focus(MAX, true);
    }
    fn update_recipe(&mut self) {
        let request = self.request();
        if matches!(request, Ok(r) if r.uncapped && r.max_width.is_none() && r.max_height.is_none() && r.format.is_none() && r.quality.is_none() && !r.fresh && self.geometry == imagein::Geometry::default())
        {
            self.session.wait_for_edit();
        } else {
            self.session
                .edit_recipe(request.map(|request| imagein::Recipe {
                    request,
                    geometry: self.geometry,
                    lossless: false,
                }));
        }
    }
    fn edited(&mut self, delayed: bool) {
        self.white = false;
        self.apply_edit(delayed)
    }
    fn apply_edit(&mut self, delayed: bool) {
        timing::mark("edit");
        self.notice = None;
        self.painter.get_mut().clear_result();
        self.update_recipe();
        self.debounce(delayed);
        if !delayed {
            self.session.begin()
        }
        self.layout();
    }
    fn edit_changed(&mut self, id: Id) {
        if self.session.stage == Stage::Saving {
            return;
        }
        let text = self.get_text(id);
        self.fields.insert(id, text);
        if self.page == Page::Editor {
            self.layout();
            return;
        }
        if id == MAX && self.limit_bytes().is_some() {
            let t = self.fields[&MAX].trim().to_ascii_lowercase();
            if t.ends_with("mb") || t.ends_with("kb") {
                self.unit = if t.ends_with("kb") {
                    Unit::Kb
                } else {
                    Unit::Mb
                };
                self.set_text(MAX, t[..t.len() - 2].trim_end());
                self.to_end(MAX);
            }
        }
        self.edited(true)
    }
    fn received(&mut self) {
        if !self.session.poll() {
            return;
        }
        if self.session.detail_reply() {
            self.layout();
            return;
        }
        self.layout();
        if self.page != Page::Main {
            return;
        }
        if self.session.stage == Stage::Saved {
            self.focus(DONE, false)
        } else if self.session.stage == Stage::Ready && self.session.error.is_some() {
            self.focus(ELSEWHERE, false)
        }
    }
    fn activate_page(&mut self, page: Page) {
        if page != Page::Main {
            self.return_focus = self.focus_id()
        }
        let resize = self.quick && (page == Page::Editor || self.page == Page::Editor);
        if page == Page::Editor {
            self.painter.get_mut().clear();
        }
        self.page = page;
        if resize {
            self.resize_mode();
        }
        self.scroll = 0;
        self.drag = None;
        self.session.cancel_intent();
        self.layout();
        self.focus(
            match page {
                Page::Editor => editor::X,
                Page::Details => WIDTH,
                Page::Appearance => THEME + self.theme as Id,
                Page::Explorer | Page::Updates => BACK,
                Page::Main => self.return_focus,
            },
            false,
        )
    }
    fn save(&mut self, path: Option<PathBuf>) {
        if self.page != Page::Main {
            return;
        }
        if self.session.stage != Stage::Ready {
            return;
        }
        timing::mark("save");
        self.notice = None;
        self.session.save(path);
        self.layout();
    }
    fn enter(&mut self) {
        if self.page == Page::Editor {
            self.editor_command(self.focus_id());
            return;
        }
        if self.page != Page::Main {
            let id = self.focus_id();
            if self
                .scene
                .node(id)
                .is_some_and(|n| n.face != Face::Edit && n.interactive())
            {
                self.command(id)
            } else {
                self.activate_page(Page::Main)
            }
            return;
        }
        let id = self.focus_id();
        if self
            .scene
            .node(id)
            .is_some_and(|n| n.interactive() && n.face != Face::Edit)
        {
            self.command(id);
            return;
        }
        if self.session.stage == Stage::Saved {
            self.command(DONE);
            return;
        }
        if self.session.stage == Stage::Empty {
            self.command(OPEN);
            return;
        }
        if self.session.stage == Stage::Ready {
            self.focus(SAVE, false)
        } else {
            self.debounce(false);
            self.session.begin();
            self.layout();
        }
    }
    fn choose(&mut self, id: Id, idx: usize) {
        match id {
            UNIT => {
                let old = self.limit_bytes();
                self.unit = if idx == 0 { Unit::Kb } else { Unit::Mb };
                if let Some(bytes) = old {
                    self.set_text(MAX, &max_for(bytes, self.unit));
                }
            }
            FORMAT => {
                self.shrink = false;
                self.format = [
                    None,
                    Some(Format::Jpg),
                    Some(Format::Png),
                    Some(Format::WebP),
                ][idx];
                self.white = false;
                if self.format == Some(Format::Png) {
                    self.quality = 0
                }
            }
            QUALITY => self.quality = idx,
            _ => return,
        }
        self.edited(false);
        if id == QUALITY && idx == 3 {
            self.focus(CUSTOM, true)
        } else {
            self.focus(MAX, true)
        }
    }
    fn command(&mut self, id: Id) {
        if self.session.stage == Stage::Saving {
            return;
        }
        if self.page != Page::Main && self.scene.node(id).is_none() {
            return;
        }
        if self.scene.node(id).is_some_and(|n| !n.enabled) {
            return;
        }
        if self.page == Page::Editor {
            self.editor_command(id);
            return;
        }
        let mut edit = false;
        match id {
            OPEN | RETRY if self.page == Page::Main => {
                self.session.cancel_intent();
                match dialogs::pick(self.hwnd, None) {
                    Ok(Some(path)) => self.open(Ok(path)),
                    Ok(None) => {}
                    Err(e) => self.notify(e, false),
                }
            }
            MODE => {
                self.quick = !self.quick;
                self.scroll = 0;
                self.painter.get_mut().clear();
                self.resize_mode();
                self.layout();
                self.focus(MAX, true);
            }
            APPEARANCE => self.activate_page(Page::Appearance),
            DETAILS => self.activate_page(Page::Details),
            EXPLORER => self.activate_page(Page::Explorer),
            UPDATES if !updates::STORE => self.activate_page(Page::Updates),
            DAILY if self.page == Page::Updates => {
                self.updates.toggle();
                self.layout();
            }
            CHECK if self.page == Page::Updates => self.check_updates(true),
            RELEASE if self.page == Page::Updates => self.view_release(),
            BACK => self.activate_page(Page::Main),
            KEEP => {
                self.keep = !self.keep;
                edit = true
            }
            FRESH => {
                self.fresh = !self.fresh;
                edit = true
            }
            SHRINK => {
                self.shrink = !self.shrink;
                edit = true
            }
            editor::OPEN => self.open_editor(),
            WHITE => {
                self.white = !self.white;
                self.apply_edit(false)
            }
            AUTO_Q => self.choose(QUALITY, 0),
            TRY_WEBP => self.choose(FORMAT, 3),
            RAISE => self.focus(MAX, true),
            THUMBNAIL => {
                if let Some(n) = self.thumbnail_size() {
                    for id in [WIDTH, HEIGHT] {
                        let v = self.fields[&id].trim().parse::<u32>().unwrap_or(n).min(n);
                        self.set_text(id, &v.to_string());
                    }
                    if self.format == Some(Format::Png) {
                        self.shrink = true;
                    }
                    edit = true;
                }
            }
            CLEAR_BOUNDS => {
                self.set_text(WIDTH, "");
                self.set_text(HEIGHT, "");
                edit = true;
            }
            RESTART => {
                self.fresh = true;
                edit = true
            }
            #[cfg(not(imagein_store))]
            ADD | REMOVE if self.page == Page::Explorer => dialogs::explorer(self.hwnd, id == ADD),
            FORMAT | JPG | PNG | WEBP => {
                let i = FORMATS.iter().position(|&f| f == id).unwrap();
                self.choose(FORMAT, i)
            }
            UNIT | QUALITY => {
                let (names, choice): (&[&str], usize) = match id {
                    UNIT => (
                        &["KB   ·   1,000 bytes", "MB   ·   1,000,000 bytes"],
                        usize::from(self.unit == Unit::Mb),
                    ),
                    _ => (
                        &[
                            "Auto   ·   balance detail and size",
                            "80",
                            "90",
                            "Custom   ·   1 to 100",
                        ],
                        self.quality,
                    ),
                };
                if let Some(n) = dialogs::menu(self.hwnd, self.controls[&id], names, choice) {
                    self.choose(id, n)
                }
            }
            SAVE => self.save(None),
            ELSEWHERE => {
                if let (Some(copy), Some(src)) = (&self.session.proof, &self.session.photo)
                    && !copy.original
                {
                    let default = src.path.with_file_name(copy.suggested(&src.path, 1));
                    match dialogs::pick(self.hwnd, Some((&default, copy.format))) {
                        Ok(Some(path)) => self.save(Some(path)),
                        Ok(None) => {}
                        Err(e) => self.notify(e, false),
                    }
                }
            }
            COPY => {
                if let Some(path) = &self.session.saved {
                    match path.to_str().map(clipboard_win::set_clipboard_string) {
                        Some(Ok(())) => self.notify("Path copied.".into(), true),
                        _ => self.notify("Clipboard is busy. Try Copy path again.".into(), false),
                    }
                }
            }
            SHOW => {
                if let Some(path) = &self.session.saved
                    && dialogs::reveal(path).is_err()
                {
                    self.notify("Cannot show that file. Try Copy path.".into(), false)
                }
            }
            DONE => self.close(),
            COMPARE => {
                self.toggle_compare();
                self.layout()
            }
            FIT | ACTUAL | NATIVE => {
                self.zoom = match id {
                    FIT => Zoom::Fit,
                    NATIVE => Zoom::Source,
                    _ => Zoom::Copy,
                };
                self.layout()
            }
            i if (PRESET..PRESET + 4).contains(&i) => {
                self.unit = Unit::Kb;
                self.set_text(MAX, &PRESETS[(i - PRESET) as usize].to_string());
                edit = true
            }
            i if (THEME..THEME + 3).contains(&i) => {
                self.theme = (i - THEME) as usize;
                self.preference_error = self.preferences.theme(self.theme).is_err();
                self.color_title();
                self.layout()
            }
            i if (ACCENT..ACCENT + 4).contains(&i) => {
                self.accent = (i - ACCENT) as usize;
                self.preference_error = self.preferences.accent(self.accent).is_err();
                self.layout()
            }
            _ => {}
        }
        if edit {
            self.edited(false);
            if (PRESET..PRESET + 4).contains(&id) || id == RESTART {
                self.focus(MAX, true)
            }
        }
    }
    fn notify(&mut self, message: String, ok: bool) {
        self.notice = Some(message);
        self.notice_ok = ok;
        self.layout()
    }
}

// Quick launch also bypasses startup for the original v1 Explorer command.
// Only an explicit launch of the desktop editor can initialize sign-in.
fn regular_editor(mode: &str) -> bool {
    !matches!(
        mode,
        "--quick"
            | "--portable"
            | "--pick"
            | "--editor"
            | "--tray"
            | "--tray-first"
            | "--tray-preview"
    )
}

fn main() {
    let mut args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.first().is_some_and(|s| s == "--timings") {
        args.remove(0);
        timing::start()
    }
    let offline = args.first().is_some_and(|s| s == "--offline");
    if offline {
        args.remove(0);
    }
    let mode = args.first().and_then(|s| s.to_str()).unwrap_or("");
    if matches!(mode, "--tray" | "--tray-first" | "--tray-preview") {
        if updates::STORE {
            return;
        }
        tray::run(
            mode == "--tray-first",
            mode == "--tray-preview" || cfg!(feature = "qa"),
        );
        return;
    }
    let startup_owner =
        !updates::STORE && regular_editor(mode) && !cfg!(feature = "qa") && !timing::enabled();
    let picker = mode == "--pick";
    if matches!(mode, "--portable" | "--editor" | "--pick") {
        args.remove(0);
    } else if startup_owner {
        tray::ensure();
    }
    let quick = args.first().is_some_and(|s| s == "--quick");
    if quick {
        args.remove(0);
    }
    let path = if !args.is_empty() || quick {
        Some(one_path(args.into_iter().map(PathBuf::from).collect()))
    } else {
        None
    };
    native::run(quick, path, picker, offline, startup_owner);
}
