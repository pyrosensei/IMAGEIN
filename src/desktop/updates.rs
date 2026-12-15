//! GitHub release notices. Only a validated version is ever displayed.
//! Never trust links, asset names, descriptions or commands from the response.
#[cfg(not(any(test, feature = "qa", imagein_store)))]
mod http;
use crate::{App, Page, wide};
use semver::Version;
use std::{
    env, fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::mpsc,
    time::{SystemTime, UNIX_EPOCH},
};
use windows_sys::Win32::UI::{
    Shell::ShellExecuteW,
    WindowsAndMessaging::{PostMessageW, SW_SHOWNORMAL},
};
pub const STORE: bool = cfg!(imagein_store);
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
pub const PREVIEW: bool = !cfg!(imagein_stable);
const PAGE: &str = "https://github.com/pyrosensei/IMAGEIN/releases";
const MAX_BODY: usize = 512 * 1024;
const DAY: u64 = 86400;

fn newer(tag: &str, preview: bool) -> Option<Version> {
    if tag.len() > 64 {
        return None;
    }
    let mut v = Version::parse(tag.strip_prefix('v').unwrap_or(tag)).ok()?;
    v.build = semver::BuildMetadata::EMPTY;
    let current = Version::parse(CURRENT).ok()?;
    ((preview || v.pre.is_empty()) && v.cmp_precedence(&current).is_gt()).then_some(v)
}
fn latest(bytes: &[u8], preview: bool) -> Option<Option<Version>> {
    if bytes.len() > MAX_BODY {
        return None;
    }
    let json: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let list = json.as_array()?;
    Some(
        list.iter()
            .filter_map(|entry| {
                if entry.get("draft")?.as_bool()?
                    || (entry.get("prerelease")?.as_bool()? && !preview)
                {
                    return None;
                }
                newer(entry.get("tag_name")?.as_str()?, preview)
            })
            .max(),
    )
}
fn read(path: &Path) -> Option<String> {
    let mut s = String::new();
    fs::File::open(path)
        .ok()?
        .take(128)
        .read_to_string(&mut s)
        .ok()?;
    Some(s)
}
fn cache(root: &Path) -> PathBuf {
    root.join(if PREVIEW { "preview" } else { "stable" })
}
fn enabled(root: &Path) -> bool {
    matches!(root.join("disabled").try_exists(), Ok(false))
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[derive(Debug, PartialEq)]
enum Reply {
    Checked(Option<Version>),
    Skipped,
    Failed,
}

// The lock covers the request too. Windows releases it even on process exit.
// Record attempts before sending so repeated offline launches stay quiet.
fn check(
    root: &Path,
    manual: bool,
    time: u64,
    get: impl FnOnce() -> Option<Vec<u8>>,
) -> Option<Reply> {
    fs::create_dir_all(root).ok()?;
    let mut lock = fs::File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(root.join("attempt"))
        .ok()?;
    if lock.try_lock().is_err() {
        return Some(Reply::Skipped);
    }
    let mut stamp = String::new();
    (&lock).take(32).read_to_string(&mut stamp).ok()?;
    if !manual
        && (!enabled(root)
            || stamp
                .parse::<u64>()
                .ok()
                .is_some_and(|t| time.saturating_sub(t) < DAY))
    {
        return Some(Reply::Skipped);
    }
    lock.set_len(0).ok()?;
    std::io::Seek::rewind(&mut lock).ok()?;
    write!(&mut lock, "{time}").ok()?;
    let result = latest(&get()?, PREVIEW)?;
    let file = cache(root);
    let temp = root.join("pending");
    fs::write(
        &temp,
        result.as_ref().map(ToString::to_string).unwrap_or_default(),
    )
    .ok()?;
    fs::rename(temp, file).ok()?;
    Some(Reply::Checked(result))
}

pub struct Updates {
    root: Option<PathBuf>,
    pub automatic: bool,
    pub offline: bool,
    pub available: Option<Version>,
    pub message: &'static str,
    pending: Option<(bool, mpsc::Receiver<Reply>)>,
}
impl Updates {
    pub fn new(offline: bool) -> Self {
        let isolated = cfg!(any(test, feature = "qa")) || crate::timing::enabled();
        let root = env::var_os(if isolated {
            "IMAGEIN_QA_PREFS"
        } else {
            "LOCALAPPDATA"
        })
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && !STORE)
        .map(|p| p.join("IMAGEIN").join("Updates"));
        let available = root
            .as_ref()
            .and_then(|p| read(&cache(p)))
            .and_then(|s| newer(&s, PREVIEW));
        let automatic = root.as_deref().is_some_and(enabled);
        Self {
            offline: offline || isolated || STORE || root.is_none(),
            automatic,
            root,
            available,
            message: "",
            pending: None,
        }
    }
    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }
    pub fn toggle(&mut self) {
        let Some(root) = &self.root else {
            return;
        };
        if self.offline {
            return;
        }
        let file = root.join("disabled");
        let outcome = if self.automatic {
            fs::create_dir_all(root).and_then(|_| fs::write(file, b"off"))
        } else {
            fs::remove_file(file)
        };
        self.automatic = enabled(root);
        self.message = if outcome.is_err() {
            "Could not save this preference."
        } else if self.automatic {
            "Daily checks enabled."
        } else {
            "Automatic checks off."
        };
    }
    fn poll(&mut self) -> bool {
        let Some((manual, rx)) = &self.pending else {
            return false;
        };
        let reply = match rx.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(mpsc::TryRecvError::Disconnected) => Reply::Failed,
            Ok(reply) => reply,
        };
        let manual = *manual;
        self.pending = None;
        self.message = match reply {
            Reply::Checked(v) => {
                self.available = v;
                if self.available.is_some() {
                    "New release available."
                } else {
                    "No newer release found."
                }
            }
            Reply::Skipped if manual => "Another check is running. Try again shortly.",
            Reply::Failed if manual => "Could not reach GitHub. Try again later.",
            _ => "",
        };
        true
    }
}

impl App {
    pub(crate) fn check_updates(&mut self, manual: bool) {
        let u = &mut self.updates;
        if u.offline || u.busy() || (!manual && (self.quick || !u.automatic)) {
            return;
        }
        let Some(root) = u.root.clone() else {
            return;
        };
        let (tx, rx) = mpsc::channel();
        let target = self.hwnd as usize;
        u.pending = Some((manual, rx));
        u.message = "";
        // No join on exit. All window-owned state stays on the UI thread.
        let _ = std::thread::Builder::new()
            .name("IMAGEIN releases".into())
            .spawn(move || {
                #[cfg(not(any(test, feature = "qa", imagein_store)))]
                let get = http::get;
                #[cfg(any(test, feature = "qa", imagein_store))]
                let get = || None;
                let result = check(&root, manual, now(), get).unwrap_or(Reply::Failed);
                if tx.send(result).is_ok() {
                    unsafe {
                        PostMessageW(target as _, crate::UPDATE_READY, 0, 0);
                    }
                }
            })
            .map_err(|_| {
                u.pending = None;
                if manual {
                    u.message = "Could not start the check.";
                }
            });
        if manual {
            self.layout();
        }
    }
    pub(crate) fn update_reply(&mut self) {
        if self.updates.poll() && matches!(self.page, Page::Main | Page::Updates) {
            self.layout();
        }
    }
    pub(crate) fn view_release(&mut self) {
        if STORE || self.updates.offline || self.updates.available.is_none() {
            return;
        }
        let result = unsafe {
            ShellExecuteW(
                self.hwnd,
                wide("open").as_ptr(),
                wide(PAGE).as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        if result as usize <= 32 {
            self.updates.message = "Could not open the browser.";
            self.layout();
        }
    }
}
#[cfg(test)]
mod tests;
