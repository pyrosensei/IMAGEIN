//! A single decoder/encoder thread per window. One pending job and one completed
//! answer are the entire mailbox. A burst of 100 drops can't queue 100 buffers.
use crate::{Photo, Proof, Request, ensure_original};
use std::{
    path::PathBuf,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
};

enum Task {
    Read(PathBuf),
    Fit(Arc<Photo>, Request),
    Save(Arc<Photo>, Arc<Proof>, Option<PathBuf>),
}
enum Reply {
    Read(Arc<Photo>),
    Fit(Arc<Proof>),
    Saved(PathBuf),
}
impl Task {
    fn run(self, flag: &AtomicBool) -> Result<Reply, String> {
        match self {
            Self::Read(path) => Photo::open(&path).map(|p| Reply::Read(Arc::new(p))),
            Self::Fit(photo, r) => photo.fit(r, flag).map(|p| Reply::Fit(Arc::new(p))),
            Self::Save(photo, p, None) if p.original => {
                ensure_original(&photo)?;
                Ok(Reply::Saved(photo.path.clone()))
            }
            Self::Save(photo, p, dest) => p.save(&photo, dest.as_deref()).map(Reply::Saved),
        }
    }
}
#[derive(Default)]
struct Slot {
    next: Option<(u64, Task, Arc<AtomicBool>)>,
    result: Option<(u64, Result<Reply, String>)>,
    exit: bool,
}
struct Worker {
    shared: Arc<(Mutex<Slot>, Condvar)>,
    serial: u64,
    flag: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Worker {
    fn new(wake: impl Fn() + Send + 'static) -> Self {
        let shared = Arc::new((Mutex::new(Slot::default()), Condvar::new()));
        let queue = Arc::clone(&shared);
        let handle = thread::Builder::new()
            .name("Fits image worker".into())
            .stack_size(4 * 1024 * 1024)
            .spawn(move || {
                let (slot, cv) = &*queue;
                loop {
                    let (serial, task, cancel) = {
                        let guard = slot.lock().unwrap();
                        let mut job = cv
                            .wait_while(guard, |s| s.next.is_none() && !s.exit)
                            .unwrap();
                        if job.exit {
                            return;
                        }
                        job.next.take().unwrap()
                    };
                    let reply =
                        std::panic::catch_unwind(|| task.run(&cancel)).unwrap_or_else(|_| {
                            Err("This picture could not be processed. Try another file.".into())
                        });
                    {
                        let mut state = slot.lock().unwrap();
                        if state.exit {
                            return;
                        }
                        if cancel.load(Ordering::Acquire) {
                            continue;
                        }
                        state.result = Some((serial, reply));
                    }
                    wake()
                }
            })
            .expect("start image worker");
        Self {
            shared,
            serial: 0,
            flag: Arc::new(AtomicBool::new(false)),
            thread: Some(handle),
        }
    }
    fn replace(&mut self, task: Option<Task>) {
        self.flag.store(true, Ordering::Release);
        self.serial = self.serial.wrapping_add(1);
        self.flag = Arc::new(AtomicBool::new(false));
        let (slot, cv) = &*self.shared;
        let mut s = slot.lock().unwrap();
        s.result = None;
        s.next = task.map(|task| (self.serial, task, self.flag.clone()));
        cv.notify_one();
    }
    fn take(&mut self) -> Option<Result<Reply, String>> {
        let (serial, reply) = self.shared.0.lock().unwrap().result.take()?;
        (serial == self.serial).then_some(reply)
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.flag.store(true, Ordering::Release);
        {
            let (slot, cv) = &*self.shared;
            let mut s = slot.lock().unwrap();
            s.exit = true;
            s.next = None;
            cv.notify_one();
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
    pub photo: Option<Arc<Photo>>,
    pub proof: Option<Arc<Proof>>,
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
        self.saved = None;
        self.error = None;
    }
    pub fn open(&mut self, path: Result<PathBuf, String>) {
        if self.stage == Stage::Saving {
            return;
        }
        self.clear();
        self.path = None;
        self.photo = None;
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
    /// Invalidate synchronously, even when we delay the next encode while typing.
    pub fn edit(&mut self, request: Result<Request, String>) {
        if self.stage == Stage::Saving {
            return;
        }
        self.request = request;
        let old_error = self.error.take();
        self.clear();
        // A new constraint does not invalidate a decode of the same source.
        if self.stage == Stage::Reading {
            return;
        }
        if self.photo.is_none() {
            self.error = old_error;
            return;
        }
        self.worker.replace(None);
        self.stage = Stage::Editing;
        if let Err(e) = &self.request {
            self.error = Some(e.clone());
            self.stage = Stage::Error;
        }
    }
    pub fn begin(&mut self) {
        if self.stage != Stage::Editing {
            return;
        }
        match (&self.photo, &self.request) {
            (Some(photo), Ok(r)) => {
                self.worker.replace(Some(Task::Fit(photo.clone(), *r)));
                self.stage = Stage::Preparing;
            }
            (_, Err(e)) => {
                self.error = Some(e.clone());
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
    pub fn save(&mut self, path: Option<PathBuf>) {
        if matches!(
            self.stage,
            Stage::Editing | Stage::Reading | Stage::Preparing
        ) && path.is_none()
            && self.request.is_ok()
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
        if self.request.as_ref().ok() != Some(&proof.request) || proof.original && path.is_some() {
            return;
        }
        self.error = None;
        self.stage = Stage::Saving;
        self.worker
            .replace(Some(Task::Save(photo.clone(), proof.clone(), path)));
    }
    pub fn poll(&mut self) -> bool {
        let Some(reply) = self.worker.take() else {
            return false;
        };
        match reply {
            Ok(Reply::Read(photo)) => {
                self.photo = Some(photo);
                self.stage = Stage::Editing;
                self.begin();
            }
            Ok(Reply::Fit(proof)) => {
                if self.request.as_ref().ok() != Some(&proof.request) {
                    return false;
                }
                self.proof = Some(proof);
                self.stage = Stage::Ready;
                if self.queued() {
                    self.save_when_ready = None;
                    self.save(None);
                }
            }
            Ok(Reply::Saved(path)) => {
                self.saved = Some(path);
                self.stage = Stage::Saved;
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
