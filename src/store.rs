//! Make an owned staging file, validate it, and commit with a non-replacing rename.
//! On Windows std::fs::rename may replace its destination, so use MoveFileExW directly.
use crate::{Photo, Pixels, Proof, filename_limit};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

static SERIAL: AtomicU64 = AtomicU64::new(1);
pub(crate) fn read_input(path: &Path) -> Result<Vec<u8>, String> {
    const MAX: u64 = 64 * 1024 * 1024;
    let mut bytes = Vec::new();
    let f =
        File::open(path).map_err(|_| "Cannot open that file. Check the path and permissions.")?;
    let meta = f.metadata().map_err(|_| "Cannot read that file.")?;
    if !meta.is_file() {
        return Err("Choose a picture file, not a folder.".into());
    }
    if meta.len() > MAX {
        return Err("The input limit is 64 MiB.".into());
    }
    bytes.reserve_exact(meta.len() as usize + 1);
    f.take(MAX + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Cannot read that file.")?;
    if bytes.len() as u64 > MAX {
        return Err("The input limit is 64 MiB.".into());
    }
    Ok(bytes)
}
#[cfg(windows)]
pub(crate) fn commit(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{MOVEFILE_WRITE_THROUGH, MoveFileExW};
    let wide = |path: &Path| {
        path.as_os_str()
            .encode_wide()
            .chain([0])
            .collect::<Vec<u16>>()
    };
    let (src, dst) = (wide(from), wide(to));
    // SAFETY: both owned UTF-16 strings are null-terminated until the call returns.
    if unsafe { MoveFileExW(src.as_ptr(), dst.as_ptr(), MOVEFILE_WRITE_THROUGH) } == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}
#[cfg(not(windows))]
pub(crate) fn commit(from: &Path, to: &Path) -> io::Result<()> {
    fs::hard_link(from, to)?;
    fs::remove_file(from)
}

struct Staging(Option<PathBuf>);
impl Drop for Staging {
    fn drop(&mut self) {
        if let Some(p) = self.0.take() {
            let _ = fs::remove_file(p);
        }
    }
}
impl Staging {
    fn prepare(dir: &Path, bytes: &[u8]) -> Result<Self, String> {
        for _ in 0..128 {
            let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
            let tmp = dir.join(format!(".fits-{}-{serial}.tmp", std::process::id()));
            let mut file = match File::create_new(&tmp) {
                Ok(f) => f,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(_) => return Err("Cannot write here. Try Save elsewhere.".into()),
            };
            let guard = Self(Some(tmp));
            let result = file.write_all(bytes).and_then(|_| file.sync_all());
            drop(file);
            result.map_err(
                |_| "Could not finish writing. Check free space and try another folder.",
            )?;
            return Ok(guard);
        }
        Err("Cannot create a temporary file here. Choose another folder.".into())
    }
}

pub fn ensure_original(photo: &Photo) -> Result<(), String> {
    if photo.unchanged() {
        Ok(())
    } else {
        Err("Source changed or moved. Open it again before saving.".into())
    }
}

impl Proof {
    pub fn suggested(&self, source: &Path, number: u32) -> String {
        let name = source.file_stem().unwrap_or_default().to_string_lossy();
        let stem: String = name.chars().take(100).collect();
        let suffix = if number <= 1 {
            String::new()
        } else {
            format!(" ({number})")
        };
        format!(
            "{stem}-under-{}{suffix}.{}",
            filename_limit(self.request.ceiling),
            self.format.ext()
        )
    }
    fn verify(&self, path: &Path) -> Result<(), String> {
        let err = "Verification failed. Do not use this copy.";
        let mut buf = Vec::with_capacity(self.bytes.len() + 1);
        File::open(path)
            .and_then(|f| f.take(self.bytes.len() as u64 + 1).read_to_end(&mut buf))
            .map_err(|_| err)?;
        if buf != self.bytes || buf.len() >= self.request.ceiling {
            return Err(err.into());
        }
        let (pixels, format) = Pixels::decode(&buf).map_err(|_| err)?;
        if format != self.format || &pixels != self.pixels.as_ref() {
            return Err(err.into());
        }
        Ok(())
    }
    /// None means a fresh numbered sibling. An explicit path is never auto-renamed.
    pub fn save(&self, source: &Photo, destination: Option<&Path>) -> Result<PathBuf, String> {
        if self.original {
            return Err("Use the original or choose Fresh copy first.".into());
        }
        if self.bytes.is_empty() || self.bytes.len() >= self.request.ceiling {
            return Err("Size check failed.".into());
        }
        if self.input_hash != source.hash || self.input_path != source.path {
            return Err("This preview belongs to a different picture.".into());
        }
        ensure_original(source)?;
        if let Some(path) = destination {
            if !self.format.matches(path) {
                return Err(format!("Choose a new .{} filename.", self.format.ext()));
            }
            if path
                .file_name()
                .is_none_or(|s| s.to_string_lossy().contains(':'))
            {
                return Err("Choose a different filename.".into());
            }
        }
        let dir = destination
            .unwrap_or(&source.path)
            .parent()
            .ok_or("Choose a folder for your copy.")?;
        let mut stage = Staging::prepare(dir, &self.bytes)?;
        let tmp = stage.0.as_ref().unwrap();
        self.verify(tmp)?;
        for i in 1..=10_000 {
            let path = destination
                .map(PathBuf::from)
                .unwrap_or_else(|| dir.join(self.suggested(&source.path, i)));
            match commit(tmp, &path) {
                Ok(()) => {
                    stage.0 = None;
                    self.verify(&path)?;
                    return Ok(path);
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists || path.exists() => {
                    if destination.is_some() {
                        return Err("File exists. Choose a new name.".into());
                    }
                }
                Err(_) => return Err("Could not finish saving here. Try Save elsewhere.".into()),
            }
        }
        Err("Too many copies. Choose a new filename.".into())
    }
}
