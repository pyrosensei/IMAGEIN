//! A single active job, one pending request and one answer per window. Worker
//! threads drain bursts and then exit. Editing invalidates the old output now,
//! while begin() is called only on the host debounce event or explicit intent.
use crate::{
    Crop, Photo, Pixels, Preview, Proof, Recipe, Request, SaveIntent, Saved, Source, check,
    metrics::{self, Metrics},
};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
};

type Original = Arc<Photo<Preview>>;
type Output = Arc<Proof<Preview>>;
#[cfg(test)]
mod tests;

/// Exact physical viewport. None samples the entire frame for a fitted preview.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub width: u32,
    pub height: u32,
    pub region: Option<Crop>,
}

pub const DISPLAY_PIXELS: u32 = 2_400_000;
type Views = [Option<Viewport>; 2];
type Surfaces = [Vec<u32>; 2];
#[derive(Default)]
struct Display {
    views: Views,
    pending: bool,
    failed: bool,
    pixels: Surfaces,
}

/// Decode each side separately and retain only its requested Windows DIB.
/// Superseded requests can stop before the second decode or during packing.
fn render(
    views: Views,
    source: &Preview,
    output: Option<&Preview>,
    flag: &AtomicBool,
) -> Result<Surfaces, String> {
    let mut result = Surfaces::default();
    let mut remaining = DISPLAY_PIXELS;
    for (i, view) in views.into_iter().enumerate() {
        let Some(Viewport {
            width,
            height,
            region,
        }) = view
        else {
            continue;
        };
        check(flag)?;
        let p = if i == 0 {
            source
        } else {
            output.ok_or("No verified copy.")?
        };
        let count = width.saturating_mul(height);
        if count == 0 || count > remaining || width.max(height) > 8192 {
            return Err("The preview exceeds the display budget.".into());
        }
        remaining -= count;
        let scaled = match &p.thumbnail().detail {
            Some(crate::preview::Detail::Original(src)) => {
                let full = Pixels::decode_checked(&src.read(flag)?, flag)?.0;
                check(flag)?;
                full.resized(width, height, region)?
            }
            Some(crate::preview::Detail::Output(bytes)) => {
                let full = Pixels::decode_output(bytes, None, flag)?.0;
                check(flag)?;
                full.resized(width, height, region)?
            }
            None => p.thumbnail().resized(width, height, region)?,
        };
        let pixels = &mut result[i];
        pixels.reserve_exact(count as usize);
        let step = scaled.channels();
        for (y, row) in scaled.data.chunks_exact(width as usize * step).enumerate() {
            check(flag)?;
            for (x, px) in row.chunks_exact(step).enumerate() {
                let color = if scaled.alpha {
                    let bg = if (x / 12 + y / 12) % 2 == 0 { 246 } else { 217 };
                    let a = u32::from(px[3]);
                    let value = |v: u8| (u32::from(v) * a + (255 - a) * bg + 127) / 255;
                    (value(px[0]) << 16) | (value(px[1]) << 8) | value(px[2])
                } else {
                    u32::from_be_bytes([0, px[0], px[1], px[2]])
                };
                pixels.push(color)
            }
        }
    }
    Ok(result)
}

enum Task {
    Detail(Views, Arc<Preview>, Option<Arc<Preview>>),
    Read(PathBuf),
    Preview(Source),
    Fit(Source, Option<Original>, Recipe),
    Save(Original, Output, SaveIntent),
}
enum Reply {
    Detail(Surfaces),
    Read(Source),
    Preview(Original),
    Fit(Option<Original>, Result<Output, String>),
    Saved(Saved),
    Stale(String),
}
impl Task {
    fn run(self, flag: &AtomicBool) -> Result<Reply, String> {
        match self {
            Self::Detail(views, source, output) => {
                render(views, &source, output.as_deref(), flag).map(Reply::Detail)
            }
            Self::Read(path) => Source::inspect(&path, flag).map(Reply::Read),
            Self::Preview(src) => src.preview(flag).map(Reply::Preview),
            Self::Fit(src, mut cache, r) => {
                let proof = src
                    .prepare_cached(r, flag, &mut cache)
                    .map(|pair| pair.proof);
                Ok(Reply::Fit(cache, proof))
            }
            Self::Save(photo, proof, intent) => match proof.save_as(&photo, intent, flag) {
                Ok(saved) => Ok(Reply::Saved(saved)),
                // A cancelled save can return to Ready only while this
                // original still matches the preview. Check on the worker.
                Err(_) if !photo.unchanged() => Ok(Reply::Stale(crate::input::CHANGED.into())),
                Err(e) => Err(e),
            },
        }
    }
}
#[derive(Default)]
struct Slot {
    next: Option<(u64, Task, Arc<AtomicBool>)>,
    result: Option<(u64, Result<Reply, String>, Metrics)>,
    running: bool,
    exit: bool,
}
struct Worker {
    shared: Arc<Mutex<Slot>>,
    serial: u64,
    flag: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    wake: Arc<Mutex<Box<dyn Fn() + Send>>>,
}
impl Worker {
    fn new(wake: impl Fn() + Send + 'static) -> Self {
        Self {
            shared: Default::default(),
            serial: 0,
            flag: Arc::new(AtomicBool::new(false)),
            thread: None,
            wake: Arc::new(Mutex::new(Box::new(wake))),
        }
    }
    fn replace(&mut self, task: Option<Task>) {
        self.flag.store(true, Ordering::Release);
        self.serial = self.serial.wrapping_add(1);
        self.flag = Arc::new(AtomicBool::new(false));
        {
            let mut s = self.shared.lock().unwrap();
            s.result = None;
            s.next = task.map(|t| (self.serial, t, self.flag.clone()));
            if s.next.is_none() || s.running {
                return;
            }
            s.running = true;
        }
        if let Some(done) = self.thread.take() {
            let _ = done.join();
        }
        let shared = self.shared.clone();
        let wake = self.wake.clone();
        let launched = thread::Builder::new()
            .name("IMAGEIN image job".into())
            .stack_size(4 * 1024 * 1024)
            .spawn(move || {
                loop {
                    let (serial, task, cancel) = {
                        let mut s = shared.lock().unwrap();
                        if s.exit {
                            s.running = false;
                            return;
                        }
                        if let Some(t) = s.next.take() {
                            t
                        } else {
                            s.running = false;
                            return;
                        }
                    };
                    let saving = matches!(&task, Task::Save(..));
                    metrics::reset();
                    let reply = std::panic::catch_unwind(|| task.run(&cancel))
                        .unwrap_or_else(|_| Err("Unable to process this file.".into()));
                    {
                        let mut s = shared.lock().unwrap();
                        if s.exit {
                            s.running = false;
                            return;
                        }
                        if !saving && cancel.load(Ordering::Acquire) {
                            continue;
                        }
                        s.result = Some((serial, reply, metrics::current()));
                    }
                    (wake.lock().unwrap())();
                }
            });
        match launched {
            Ok(handle) => self.thread = Some(handle),
            Err(_) => {
                let mut s = self.shared.lock().unwrap();
                s.next = None;
                s.running = false;
                s.result = Some((
                    self.serial,
                    Err("Cannot start the image job.".into()),
                    Metrics::default(),
                ));
                drop(s);
                (self.wake.lock().unwrap())();
            }
        }
    }
    fn take(&mut self) -> Option<(Result<Reply, String>, Metrics)> {
        let (serial, reply, m) = self.shared.lock().unwrap().result.take()?;
        (serial == self.serial).then_some((reply, m))
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.flag.store(true, Ordering::Release);
        {
            let mut s = self.shared.lock().unwrap();
            s.exit = true;
            s.next = None;
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stage {
    Empty,
    Reading,
    Editing,
    Preparing,
    Ready,
    Saving,
    Saved,
    Error,
}

pub struct Session {
    worker: Worker,
    display: Display,
    detail_reply: bool,
    waiting: bool,
    // Decoder-scaled thumbnails are suitable for framing, never for proof.
    provisional: bool,
    pub stage: Stage,
    pub path: Option<PathBuf>,
    pub source: Option<Source>,
    pub photo: Option<Original>,
    pub proof: Option<Output>,
    pub recipe: Result<Recipe, String>,
    // A partially typed limit must never reset a crop or a lossless request.
    retained: Option<(crate::Geometry, bool)>,
    pub recovery: Option<PathBuf>,
    pub last_job: Metrics,
    pub saved: Option<PathBuf>,
    pub error: Option<String>,
    pub request: Result<Request, String>,
    /// Each edit invalidates the proof and revokes any pending save intent.
    pub generation: u64,
    save_when_ready: Option<u64>,
}
impl Session {
    pub fn new(wake: impl Fn() + Send + 'static) -> Self {
        Self {
            worker: Worker::new(wake),
            display: Display::default(),
            detail_reply: false,
            waiting: false,
            provisional: false,
            stage: Stage::Empty,
            path: None,
            source: None,
            recipe: Ok(Recipe::default()),
            retained: Some(Default::default()),
            recovery: None,
            last_job: Default::default(),
            photo: None,
            proof: None,
            saved: None,
            error: None,
            request: Ok(Request::default()),
            generation: 0,
            save_when_ready: None,
        }
    }
    /// Read the source for framing without choosing an export request.
    pub fn waiting(wake: impl Fn() + Send + 'static) -> Self {
        let mut session = Self::new(wake);
        session.wait_for_edit();
        session
    }
    pub fn awaiting_edit(&self) -> bool {
        self.waiting
    }
    /// A blank draft is neither an invalid edit nor permission to export.
    /// Keep an in-flight header read. Its reply will use the latest draft.
    pub fn wait_for_edit(&mut self) {
        if self.locked() || self.waiting {
            return;
        }
        self.waiting = true;
        self.request = Err("Choose a size or edit.".into());
        self.recipe = Err("Choose a size or edit.".into());
        let old_error = self.error.take();
        self.clear();
        if self.source.is_none() {
            self.error = old_error;
            return;
        }
        self.stage = Stage::Editing;
        self.preview_if_needed();
    }
    fn preview_if_needed(&mut self) {
        let task = self
            .source
            .as_ref()
            .filter(|_| self.photo.is_none())
            .cloned()
            .map(Task::Preview);
        self.worker.replace(task);
    }
    fn clear(&mut self) {
        self.drop_display();
        self.generation = self.generation.wrapping_add(1);
        self.save_when_ready = None;
        self.proof = None;
        self.recovery = None;
        self.saved = None;
        self.error = None;
    }
    pub fn open(&mut self, path: Result<PathBuf, String>) {
        if self.stage == Stage::Saving {
            return;
        }
        self.clear();
        self.path = None;
        self.source = None;
        self.photo = None;
        self.provisional = false;
        // A crop and permission to flatten belong to one source only.
        self.retained = Some((
            Default::default(),
            self.retained.is_some_and(|(_, lossless)| lossless),
        ));
        if let Ok(r) = &mut self.recipe {
            r.geometry = Default::default();
            r.request.white = false;
            self.request = Ok(r.request)
        }
        match path {
            Ok(path) => {
                self.path = Some(path.clone());
                self.worker.replace(Some(Task::Read(path)));
                self.stage = Stage::Reading;
            }
            Err(message) => {
                self.worker.replace(None);
                self.error = Some(message);
                self.stage = Stage::Error;
            }
        }
    }
    pub fn edit(&mut self, request: Result<Request, String>) {
        let Some((geometry, lossless)) = self.retained else {
            // Correct the incomplete geometry first with a full recipe.
            return;
        };
        self.update(request.map(|request| Recipe {
            request,
            geometry,
            lossless,
        }))
    }
    pub fn edit_recipe(&mut self, recipe: Result<Recipe, String>) {
        if self.locked() {
            return;
        }
        self.retained = recipe.as_ref().ok().map(|r| (r.geometry, r.lossless));
        self.update(recipe)
    }
    fn locked(&self) -> bool {
        self.stage == Stage::Saving || self.stage == Stage::Saved && self.source.is_none()
    }
    fn update(&mut self, recipe: Result<Recipe, String>) {
        if self.locked() {
            return;
        }
        self.waiting = false;
        self.request = recipe.clone().map(|r| r.request);
        self.recipe = recipe;
        let old_error = self.error.take();
        self.clear();
        if self.stage == Stage::Reading {
            return;
        }
        if self.source.is_none() {
            self.error = old_error;
            return;
        }
        self.worker.replace(None);
        self.stage = Stage::Editing;
        if let Err(e) = &self.recipe {
            self.error = Some(e.clone());
            self.stage = Stage::Error
        }
    }
    pub fn begin(&mut self) {
        if self.stage != Stage::Editing || self.waiting {
            return;
        }
        match (&self.source, &self.recipe) {
            (Some(src), Ok(recipe)) => {
                let cache = if self.provisional {
                    None
                } else {
                    self.photo.clone()
                };
                self.worker
                    .replace(Some(Task::Fit(src.clone(), cache, *recipe)));
                self.stage = Stage::Preparing;
            }
            (_, Err(message)) => {
                self.error = Some(message.clone());
                self.stage = Stage::Error;
            }
            _ => {}
        }
    }
    pub fn queued(&self) -> bool {
        self.save_when_ready == Some(self.generation)
    }
    pub fn cancel_intent(&mut self) {
        self.save_when_ready = None
    }
    pub fn cancel(&mut self) {
        self.cancel_intent();
        if self.stage == Stage::Saving {
            // Preserve completion delivery if the commit already won the race.
            self.worker.flag.store(true, Ordering::Release);
            return;
        }
        self.worker.replace(None);
        self.clear();
        self.photo = None;
        self.source = None;
        self.path = None;
        self.stage = Stage::Empty
    }
    pub fn save(&mut self, path: Option<PathBuf>) {
        self.save_intent(
            path.map(SaveIntent::Elsewhere)
                .unwrap_or(SaveIntent::Beside),
        )
    }
    pub fn save_intent(&mut self, intent: SaveIntent) {
        // A newer destination always revokes a queued sibling save. Save-as
        // and replace require an actual ready proof before they can commit.
        self.cancel_intent();
        if self.waiting {
            return;
        }
        if matches!(
            self.stage,
            Stage::Editing | Stage::Reading | Stage::Preparing
        ) && matches!(&intent, SaveIntent::Beside)
            && self.recipe.is_ok()
        {
            self.save_when_ready = Some(self.generation);
            self.begin();
            return;
        }
        if self.stage != Stage::Ready {
            return;
        }
        let (Some(photo), Some(proof)) = (&self.photo, &self.proof) else {
            return;
        };
        if self.recipe.as_ref().ok() != Some(&proof.recipe)
            || self.request.as_ref().ok() != Some(&proof.request)
            || proof.original && !matches!(&intent, SaveIntent::Beside)
        {
            return;
        }
        let task = Task::Save(photo.clone(), proof.clone(), intent);
        self.drop_display();
        self.error = None;
        self.stage = Stage::Saving;
        self.worker.replace(Some(task));
    }
    fn drop_display(&mut self) {
        if self.display.pending {
            self.worker.replace(None);
        }
        self.display = Display::default();
    }
    /// Layout and pan are the only producers. A display request may replace
    /// another display request, but never a read, encode or commit.
    pub fn request_display(&mut self, source: Option<Viewport>, output: Option<Viewport>) {
        let views = [source, output];
        if views == self.display.views {
            return;
        }
        self.drop_display();
        if views == [None, None]
            || !(matches!(self.stage, Stage::Ready | Stage::Saved)
                || (self.stage == Stage::Editing && self.waiting))
        {
            return;
        }
        let Some(photo) = self.photo.as_ref() else {
            return;
        };
        if output.is_some() && self.proof.is_none() {
            return;
        }
        let copy = output.and_then(|_| self.proof.as_ref().map(|proof| proof.pixels.clone()));
        self.display.views = views;
        self.display.pending = true;
        self.worker
            .replace(Some(Task::Detail(views, photo.pixels.clone(), copy)));
    }
    pub fn display_pixels(&self, output: bool, view: Viewport) -> Option<&[u32]> {
        let i = usize::from(output);
        (self.display.views[i] == Some(view) && !self.display.pending && !self.display.failed)
            .then_some(&self.display.pixels[i])
    }
    pub fn display_failed(&self) -> bool {
        self.display.failed
    }
    pub fn detail_reply(&self) -> bool {
        self.detail_reply
    }
    pub fn poll(&mut self) -> bool {
        self.detail_reply = false;
        let Some((reply, m)) = self.worker.take() else {
            return false;
        };
        if self.display.pending {
            self.display.pending = false;
            self.detail_reply = true;
            match reply {
                Ok(Reply::Detail(pixels)) => self.display.pixels = pixels,
                Err(_) => self.display.failed = true,
                _ => unreachable!("display request lost worker ownership"),
            }
            return true;
        }
        self.last_job = m;
        match reply {
            Ok(Reply::Detail(_)) => return false,
            Ok(Reply::Read(input)) => {
                self.source = Some(input);
                self.stage = Stage::Editing;
                if self.waiting {
                    self.preview_if_needed();
                } else {
                    self.begin();
                }
            }
            Ok(Reply::Preview(photo)) => {
                self.photo = Some(photo);
                self.provisional = true;
            }
            Ok(Reply::Fit(photo, result)) => {
                self.photo = photo;
                self.provisional = false;
                match result {
                    Ok(proof) if self.recipe.as_ref().ok() == Some(&proof.recipe) => {
                        self.proof = Some(proof);
                        self.stage = Stage::Ready;
                        if self.queued() {
                            self.save_when_ready = None;
                            self.save(None);
                        }
                    }
                    Ok(_) => return false,
                    Err(e) => {
                        self.error = Some(e);
                        self.save_when_ready = None;
                        self.stage = Stage::Error
                    }
                }
            }
            Ok(Reply::Saved(saved)) => {
                self.saved = Some(saved.path);
                self.recovery = saved.recovery;
                self.stage = Stage::Saved;
                if self.recovery.is_some() {
                    self.photo = None;
                    self.proof = None;
                    self.source = None;
                }
            }
            Ok(Reply::Stale(e)) => {
                self.clear();
                self.error = Some(e);
                self.proof = None;
                self.source = None;
                self.photo = None;
                self.stage = Stage::Error;
            }
            Err(e) => {
                self.error = Some(e);
                self.save_when_ready = None;
                self.stage = if self.stage == Stage::Saving {
                    Stage::Ready
                } else {
                    Stage::Error
                };
            }
        }
        true
    }
}

pub fn one_path(mut files: Vec<PathBuf>) -> Result<PathBuf, String> {
    match files.len() {
        1 if !files[0].as_os_str().is_empty() => Ok(files.remove(0)),
        0 => Err("Choose one JPEG, PNG or WebP picture.".into()),
        _ => Err("Open just one picture at a time. No files were processed.".into()),
    }
}
