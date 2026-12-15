//! A single active job, one pending request and one answer per window. Worker
//! threads drain bursts and then exit. Editing invalidates the old output now,
//! while begin() is called only on the host debounce event or explicit intent.
use crate::{
    Photo, Preview, Proof, Recipe, Request, SaveIntent, Saved, Source,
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
enum Task {
    Read(PathBuf),
    Fit(Source, Option<Original>, Recipe),
    Save(Original, Output, SaveIntent),
}
enum Reply {
    Read(Source),
    Fit(Option<Original>, Result<Output, String>),
    Saved(Saved),
    Stale(String),
}
impl Task {
    fn run(self, flag: &AtomicBool) -> Result<Reply, String> {
        match self {
            Self::Read(path) => Source::inspect(&path, flag).map(Reply::Read),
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
    fn clear(&mut self) {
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
        if self.stage != Stage::Editing {
            return;
        }
        match (&self.source, &self.recipe) {
            (Some(src), Ok(recipe)) => {
                self.worker
                    .replace(Some(Task::Fit(src.clone(), self.photo.clone(), *recipe)));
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
        self.error = None;
        self.stage = Stage::Saving;
        self.worker
            .replace(Some(Task::Save(photo.clone(), proof.clone(), intent)));
    }
    pub fn poll(&mut self) -> bool {
        let Some((reply, m)) = self.worker.take() else {
            return false;
        };
        self.last_job = m;
        match reply {
            Ok(Reply::Read(input)) => {
                self.source = Some(input);
                self.stage = Stage::Editing;
                self.begin();
            }
            Ok(Reply::Fit(photo, result)) => {
                self.photo = photo;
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
