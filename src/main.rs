#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
use eframe::egui::*;
use fits::{Photo, Proof, limit};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
#[cfg(feature = "qa")]
mod qa;
mod view;

enum Reply {
    Open(Result<Arc<Photo>, String>),
    Proof(Result<Arc<Proof>, String>),
    Saved(Result<PathBuf, String>),
}
struct Fits {
    path: Option<PathBuf>,
    saved: Option<PathBuf>,
    photo: Option<Arc<Photo>>,
    proof: Option<Arc<Proof>>,
    source: Option<TextureHandle>,
    copy: Option<TextureHandle>,
    generation: Arc<AtomicUsize>,
    inbox: Option<mpsc::Receiver<Reply>>,
    due: Option<Instant>,
    compare: bool,
    actual: bool,
    center: Vec2,
    white: bool,
    limit: String,
    error: Option<String>,
    saving: bool,
    copied: bool,
    theme: usize,
    accent: usize,
    appearance: bool,
    #[cfg(feature = "qa")]
    qa: qa::Run,
}

impl Fits {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let ctx = &cc.egui_ctx;
        let mut fonts = FontDefinitions::default();
        for (name, file) in [("regular", "segoeui.ttf"), ("bold", "seguisb.ttf")] {
            if let Ok(data) = std::fs::read(
                PathBuf::from(std::env::var_os("WINDIR").unwrap_or("C:\\Windows".into()))
                    .join("Fonts")
                    .join(file),
            ) {
                fonts
                    .font_data
                    .insert(name.into(), Arc::new(FontData::from_owned(data)));
                let mut list = fonts.families[&FontFamily::Proportional].clone();
                list.insert(0, name.into());
                let family = if name == "regular" {
                    FontFamily::Proportional
                } else {
                    FontFamily::Name("bold".into())
                };
                fonts.families.insert(family, list);
            }
        }
        fonts
            .families
            .entry(FontFamily::Name("bold".into()))
            .or_insert_with(|| vec!["Hack".into()]);
        ctx.set_fonts(fonts);
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        let mut app = Self {
            path: None,
            saved: None,
            photo: None,
            proof: None,
            source: None,
            copy: None,
            generation: Arc::default(),
            inbox: None,
            due: None,
            compare: false,
            actual: false,
            center: Vec2::splat(0.5),
            white: false,
            limit: "200".into(),
            error: None,
            saving: false,
            copied: false,
            theme: 0,
            accent: 0,
            appearance: false,
            #[cfg(feature = "qa")]
            qa: qa::Run::default(),
        };
        if let Some(path) = std::env::args_os().nth(1) {
            app.open(ctx, path.into())
        }
        app
    }
    fn work(
        &mut self,
        ctx: &Context,
        f: impl FnOnce(Arc<AtomicUsize>, usize) -> Reply + Send + 'static,
    ) {
        let (tx, rx) = mpsc::channel();
        self.inbox = Some(rx);
        let generation = self.generation.clone();
        let n = generation.fetch_add(1, Ordering::Relaxed) + 1;
        let wake = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(f(generation, n));
            wake.request_repaint();
        });
    }
    fn reset(&mut self) {
        self.generation.fetch_add(1, Ordering::Relaxed);
        self.inbox = None;
        self.proof = None;
        self.copy = None;
        self.error = None;
        self.saved = None;
        self.copied = false;
        self.due = None;
    }
    fn open(&mut self, ctx: &Context, path: PathBuf) {
        if self.saving {
            return;
        }
        self.reset();
        self.photo = None;
        self.source = None;
        self.white = false;
        self.actual = false;
        self.compare = false;
        self.center = Vec2::splat(0.5);
        self.path = Some(path.clone());
        self.work(ctx, move |_, _| {
            Reply::Open(Photo::open(&path).map(Arc::new))
        });
    }
    fn choose(&mut self, ctx: &Context) {
        if !self.saving
            && let Some(p) = rfd::FileDialog::new()
                .add_filter("Picture", &["jpeg", "jpg", "png"])
                .pick_file()
        {
            self.open(ctx, p)
        }
    }
    fn queue(&mut self, ctx: &Context, ms: u64) {
        if self.saving || self.photo.is_none() {
            return;
        }
        self.reset();
        if self.needs_white() || limit(&self.limit).is_none() {
            return;
        }
        let wait = Duration::from_millis(ms);
        self.due = Some(Instant::now() + wait);
        ctx.request_repaint_after(wait);
    }
    fn needs_white(&self) -> bool {
        self.photo.as_ref().is_some_and(|p| p.transparent) && !self.white
    }
    fn save(&mut self, ctx: &Context) {
        if self.saving {
            return;
        }
        let (Some(proof), Some(path)) = (self.proof.clone(), &self.path) else {
            return;
        };
        let name = format!(
            "{}-under-{}KB.jpg",
            path.file_stem().unwrap_or_default().to_string_lossy(),
            self.limit
        );
        if let Some(out) = rfd::FileDialog::new()
            .set_file_name(name)
            .add_filter("JPEG", &["jpg", "jpeg"])
            .save_file()
        {
            self.write_copy(ctx, proof, out)
        }
    }
    fn write_copy(&mut self, ctx: &Context, proof: Arc<Proof>, out: PathBuf) {
        self.error = None;
        self.saving = true;
        self.saved = None;
        self.copied = false;
        self.work(ctx, move |_, _| Reply::Saved(proof.save(&out).map(|_| out)));
    }
    fn poll(&mut self, ctx: &Context) {
        if let Some(rx) = &self.inbox {
            match rx.try_recv() {
                Ok(r) => {
                    self.inbox = None;
                    self.saving = false;
                    match r {
                        Reply::Open(Ok(photo)) => {
                            self.photo = Some(photo);
                            self.queue(ctx, 0)
                        }
                        Reply::Proof(Ok(proof)) => self.proof = Some(proof),
                        Reply::Saved(Ok(path)) => self.saved = Some(path),
                        Reply::Saved(Err(e)) | Reply::Proof(Err(e)) | Reply::Open(Err(e)) => {
                            self.error = Some(e)
                        }
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.saving = false;
                    self.inbox = None;
                    self.error = Some("Could not process this file.".into())
                }
                _ => {}
            }
        }
        if let Some(due) = self.due {
            if due > Instant::now() {
                ctx.request_repaint_after(due.saturating_duration_since(Instant::now()));
                return;
            }
            self.due = None;
            if let (Some(photo), Some(max)) = (self.photo.clone(), limit(&self.limit)) {
                let white = self.white;
                self.work(ctx, move |g, id| {
                    Reply::Proof(
                        photo
                            .fit(max, white, || g.load(Ordering::Relaxed) != id)
                            .map(Arc::new),
                    )
                });
            }
        }
    }
}

impl eframe::App for Fits {
    #[cfg(feature = "qa")]
    fn raw_input_hook(&mut self, _: &Context, input: &mut RawInput) {
        qa::input(self, input)
    }
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        if self.saving && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose)
        }
        self.poll(ctx);
        if !self.saving {
            if let Some(p) = ctx.input(|i| i.raw.dropped_files.first().and_then(|d| d.path.clone()))
            {
                self.open(ctx, p)
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::O)) {
                self.choose(ctx)
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::S)) {
                self.save(ctx)
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::Q)) {
                ctx.send_viewport_cmd(ViewportCommand::Close)
            }
        }
        #[cfg(feature = "qa")]
        qa::step(self, ctx);
        self.draw(ctx);
    }
}
fn main() -> eframe::Result {
    let icon = IconData {
        rgba: (0..64 * 64)
            .flat_map(|i| {
                let (x, y) = (i % 64i32, i / 64);
                if (x - 32).abs().max((y - 32).abs()) > 27
                    && (x - 32).abs().min((y - 32).abs()) > 23
                {
                    [0, 0, 0, 0]
                } else if ((13..=27).contains(&x) && (y - x - 17).abs() < 6)
                    || ((27..=51).contains(&x) && (y + x - 71).abs() < 6)
                {
                    [255, 255, 255, 255]
                } else {
                    [74, 67, 217, 255]
                }
            })
            .collect(),
        width: 64,
        height: 64,
    };
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_icon(icon)
            .with_inner_size([974., 628.])
            .with_min_inner_size([760., 556.])
            .with_drag_and_drop(true),
        centered: true,
        ..Default::default()
    };
    eframe::run_native("Fits", options, Box::new(|cc| Ok(Box::new(Fits::new(cc)))))
}
