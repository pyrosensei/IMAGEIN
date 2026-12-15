//! Verified copies and opt-in, recoverable replacement for local Windows files.
//! Lock each opened file across validation and a no-replace rename. A failed
//! save can only clean up its own staging handle, never a guessed pathname.
use crate::{
    Photo, Pixels, Proof, Recipe, check, filename_limit,
    input::CHANGED,
    metrics::{Phase, span},
};
use sha2::{Digest, Sha256};
use std::os::windows::{
    ffi::OsStrExt,
    fs::{MetadataExt, OpenOptionsExt},
    io::AsRawHandle,
};
use std::{
    fs::{File, OpenOptions},
    io::{self, Read, Seek, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Weak,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};
use windows_sys::Win32::Storage::FileSystem::{
    DELETE, FILE_ATTRIBUTE_REPARSE_POINT, FILE_DISPOSITION_INFO, FILE_FLAG_OPEN_REPARSE_POINT,
    FILE_GENERIC_READ, FILE_GENERIC_WRITE, FILE_ID_INFO, FILE_RENAME_INFO, FILE_SHARE_READ,
    FileDispositionInfo, FileIdInfo, FileRenameInfo, GetFileInformationByHandleEx,
    SetFileInformationByHandle,
};

static SERIAL: AtomicU64 = AtomicU64::new(1);
pub(crate) fn read_input(path: &Path) -> Result<Vec<u8>, String> {
    read_checked(path, &AtomicBool::new(false))
}
pub(crate) fn read_checked(path: &Path, cancel: &AtomicBool) -> Result<Vec<u8>, String> {
    read_limited(path, crate::limits::INPUT_MAX, cancel)
}
fn read_limited(path: &Path, limit: usize, cancel: &AtomicBool) -> Result<Vec<u8>, String> {
    check(cancel)?;
    let mut f =
        File::open(path).map_err(|_| "Cannot open that file. Check the path and permissions.")?;
    let meta = f.metadata().map_err(|_| "Cannot read that file.")?;
    if !meta.is_file() {
        return Err("Choose a picture file, not a folder.".into());
    }
    if meta.len() > limit as u64 {
        return Err("The input limit is 64 MiB.".into());
    }
    let mut data = vec![0; meta.len() as usize];
    for chunk in data.chunks_mut(256 * 1024) {
        check(cancel)?;
        f.read_exact(chunk).map_err(|_| CHANGED)?;
    }
    if f.read(&mut [0]).map_err(|_| CHANGED)? != 0 {
        return Err(CHANGED.into());
    }
    Ok(data)
}
fn matches(mut file: &File, len: usize, hash: [u8; 32], cancel: &AtomicBool) -> Result<(), String> {
    if file.metadata().map_err(|_| CHANGED)?.len() != len as u64 {
        return Err(CHANGED.into());
    }
    file.rewind().map_err(|_| CHANGED)?;
    let mut buf = [0; 64 * 1024];
    let mut h = Sha256::new();
    let mut remaining = len;
    while remaining != 0 {
        check(cancel)?;
        let n = remaining.min(buf.len());
        file.read_exact(&mut buf[..n]).map_err(|_| CHANGED)?;
        h.update(&buf[..n]);
        remaining -= n;
    }
    if <[u8; 32]>::from(h.finalize()) != hash || file.read(&mut [0]).map_err(|_| CHANGED)? != 0 {
        return Err(CHANGED.into());
    }
    Ok(())
}
pub(crate) fn unchanged(path: &Path, len: usize, hash: [u8; 32]) -> bool {
    File::open(path).is_ok_and(|f| matches(&f, len, hash, &AtomicBool::new(false)).is_ok())
}
pub fn ensure_original<P>(photo: &Photo<P>) -> Result<(), String> {
    lock_source(photo, false, &AtomicBool::new(false)).map(drop)
}

fn lock_source<P>(source: &Photo<P>, replace: bool, cancel: &AtomicBool) -> Result<File, String> {
    check(cancel)?;
    let mut open = OpenOptions::new();
    open.read(true).share_mode(FILE_SHARE_READ);
    if replace {
        open.access_mode(FILE_GENERIC_READ | DELETE)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let input = open
        .open(&source.path)
        .map_err(|_| "Source changed, moved or is busy. Open it again.")?;
    if replace {
        let meta = input.metadata().map_err(|_| CHANGED)?;
        if !meta.is_file()
            || meta.permissions().readonly()
            || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
        {
            return Err("Choose Save elsewhere for a read-only file or a link.".into());
        }
    }
    matches(&input, source.size, source.hash, cancel)?;
    Ok(input)
}

// The same path and bytes may belong to a *different* file after confirmation.
// Only replacement requires a file system that can identify the actual object.
#[derive(PartialEq, Eq, Debug)]
struct FileKey(u64, [u8; 16]);
fn file_key(file: &File) -> Result<FileKey, String> {
    let mut id = FILE_ID_INFO::default();
    // SAFETY: query a live file handle into the matching fixed-size structure.
    if unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FileIdInfo,
            std::ptr::from_mut(&mut id).cast(),
            std::mem::size_of_val(&id) as u32,
        )
    } == 0
    {
        return Err("Cannot confirm this file's identity. Save a separate copy.".into());
    }
    Ok(FileKey(id.VolumeSerialNumber, id.FileId.Identifier))
}

fn rename_open(f: &File, dest: &Path) -> io::Result<()> {
    let dest = std::path::absolute(dest)?;
    let name: Vec<u16> = dest.as_os_str().encode_wide().collect();
    if name.contains(&0) || name.len() > 32760 {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let bytes = std::mem::size_of::<FILE_RENAME_INFO>() + name.len() * 2;
    let mut buf = vec![0usize; bytes.div_ceil(std::mem::size_of::<usize>())];
    let info = buf.as_mut_ptr().cast::<FILE_RENAME_INFO>();
    // SAFETY: usize storage gives pointer alignment and space for the variable
    // UTF-16 name. Zeroed Flags leave ReplaceIfExists false. The kernel has
    // borrowed the inputs only for the duration of this synchronous call.
    unsafe {
        (*info).FileNameLength = (name.len() * 2) as u32;
        std::ptr::copy_nonoverlapping(
            name.as_ptr(),
            std::ptr::addr_of_mut!((*info).FileName).cast::<u16>(),
            name.len(),
        );
        if SetFileInformationByHandle(f.as_raw_handle(), FileRenameInfo, info.cast(), bytes as u32)
            == 0
        {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

fn delete_on_close(f: &File, yes: bool) -> io::Result<()> {
    let info = FILE_DISPOSITION_INFO { DeleteFile: yes };
    // SAFETY: the structure is initialized, fixed size and borrowed synchronously.
    if unsafe {
        SetFileInformationByHandle(
            f.as_raw_handle(),
            FileDispositionInfo,
            std::ptr::from_ref(&info).cast(),
            std::mem::size_of_val(&info) as u32,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
struct Staging {
    file: File,
    committed: bool,
}
impl Drop for Staging {
    fn drop(&mut self) {
        if !self.committed {
            let _ = delete_on_close(&self.file, true);
        }
    }
}
impl Staging {
    fn prepare(dir: &Path, bytes: &[u8], cancel: &AtomicBool) -> Result<Self, String> {
        for _ in 0..128 {
            check(cancel)?;
            let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
            let path = dir.join(format!(".imagein-{}-{serial}.tmp", std::process::id()));
            let file = match OpenOptions::new()
                .read(true)
                .write(true)
                .create_new(true)
                .share_mode(0)
                .access_mode(FILE_GENERIC_READ | FILE_GENERIC_WRITE | DELETE)
                .open(path)
            {
                Ok(f) => f,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(_) => return Err("Cannot write here. Try Save elsewhere.".into()),
            };
            let mut stage = Self {
                file,
                committed: false,
            };
            delete_on_close(&stage.file, true)
                .map_err(|_| "This folder cannot stage a safe copy.")?;
            for chunk in bytes.chunks(256 * 1024) {
                check(cancel)?;
                stage
                    .file
                    .write_all(chunk)
                    .map_err(|_| "Could not finish writing. Check free space.")?;
            }
            stage
                .file
                .sync_all()
                .map_err(|_| "Could not flush the copy. Check free space.")?;
            return Ok(stage);
        }
        Err("Cannot reserve a temporary file. Try another folder.".into())
    }
    fn commit(&mut self, dest: &Path) -> io::Result<()> {
        delete_on_close(&self.file, false)?;
        let result = rename_open(&self.file, dest);
        self.committed = result.is_ok();
        if !self.committed {
            let _ = delete_on_close(&self.file, true);
        }
        result
    }

    // Even after rename we still have the only writable handle. Remove just
    // this failed output by handle and close it before attempting restoration.
    fn discard(self) -> io::Result<()> {
        let deleted = delete_on_close(&self.file, true);
        drop(self);
        deleted
    }
}

/// This single-use token binds the user's decision to a specific path, input
/// digest, output digest and recipe. A prior preview cannot authorize a new job.
#[derive(Debug)]
pub struct ReplaceConsent {
    path: PathBuf,
    key: FileKey,
    generation: Weak<Vec<u8>>,
    source: [u8; 32],
    output: [u8; 32],
    recipe: Recipe,
}
#[derive(Debug)]
pub enum SaveIntent {
    Beside,
    Elsewhere(PathBuf),
    Replace(ReplaceConsent),
}
#[derive(Debug, Clone)]
pub struct Saved {
    pub path: PathBuf,
    pub recovery: Option<PathBuf>,
    pub reused: bool,
}

impl<P> Proof<P> {
    pub fn suggested(&self, source: &Path, number: u32) -> String {
        let name = source.file_stem().unwrap_or_default().to_string_lossy();
        let stem: String = name.chars().take(100).collect();
        let suffix = if number <= 1 {
            String::new()
        } else {
            format!(" ({number})")
        };
        let tag = match self.request.byte_target() {
            Some(n) => format!("under-{}", filename_limit(n)),
            None => "edited".to_owned(),
        };
        format!("{stem}-{tag}{suffix}.{}", self.format.ext())
    }
    /// Check a committed copy by pathname using the very same bytes that
    /// were proved. This can verify an export above the input-size guard.
    pub fn verify_saved(&self, path: &Path, cancel: &AtomicBool) -> Result<(), String> {
        check(cancel)?;
        if self.original
            || !self.format.matches(path)
            || self.recipe != self.verified_recipe
            || self.request != self.verified_recipe.request
        {
            return Err("Choose this proof's exported copy.".into());
        }
        let file = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(path)
            .map_err(|_| "Cannot reopen the saved copy.")?;
        self.verify(&file, cancel)
    }
    fn verify(&self, mut file: &File, cancel: &AtomicBool) -> Result<(), String> {
        let _time = span(Phase::Verify);
        check(cancel)?;
        let err = "Verification failed. Do not use this copy.";
        let len = self.bytes.len();
        if len == 0
            || len != self.size
            || !self.request.accepts(len)
            || file.metadata().map_err(|_| err)?.len() != len as u64
        {
            return Err(err.into());
        }
        file.rewind().map_err(|_| err)?;
        let mut buf = [0; 64 * 1024];
        for expected in self.bytes.chunks(buf.len()) {
            check(cancel)?;
            let block = &mut buf[..expected.len()];
            file.read_exact(block).map_err(|_| err)?;
            if block != expected {
                return Err(err.into());
            }
        }
        if file.read(&mut [0]).map_err(|_| err)? != 0 {
            return Err(err.into());
        }
        // The locked file and this immutable buffer have just compared
        // equal, including EOF. Do not allocate a second encoded image.
        let (pixels, format) =
            Pixels::decode_output(&self.bytes, self.request.byte_target(), cancel)?;
        check(cancel)?;
        if format != self.format || pixels.digest() != self.pixel_hash {
            return Err(err.into());
        }
        check(cancel)
    }
    fn belongs<Q>(&self, source: &Photo<Q>) -> Result<(), String> {
        if self.input_hash != source.hash
            || self.input_path != source.path
            || self.recipe.request != self.request
            || self.recipe != self.verified_recipe
            || self.original != self.bytes.is_empty()
            || (self.original
                && (self.size != source.size
                    || !self.request.accepts(self.size)
                    || self.format != source.format
                    || !self.format.matches(&source.path)
                    || self.encoding != crate::Encoding::Original))
        {
            return Err("This result belongs to a different file or setting.".into());
        }
        Ok(())
    }
    /// Only call this after separate, explicit confirmation of this preview.
    pub fn confirm_replacement<Q>(&self, source: &Photo<Q>) -> Result<ReplaceConsent, String> {
        self.belongs(source)?;
        if self.original
            || self.format != source.format
            || !self.format.matches(&source.path)
            || source
                .path
                .file_name()
                .is_none_or(|n| n.to_string_lossy().contains(':'))
        {
            return Err("Replace requires a fresh copy in the same file format.".into());
        }
        let input = lock_source(source, true, &AtomicBool::new(false))?;
        Ok(ReplaceConsent {
            path: source.path.clone(),
            key: file_key(&input)?,
            generation: Arc::downgrade(&self.bytes),
            source: source.hash,
            output: Sha256::digest(&*self.bytes).into(),
            recipe: self.recipe,
        })
    }
    pub fn save<Q>(
        &self,
        source: &Photo<Q>,
        destination: Option<&Path>,
    ) -> Result<PathBuf, String> {
        if self.original {
            return Err("Use the original or choose Fresh copy first.".into());
        }
        let intent = destination
            .map(|p| SaveIntent::Elsewhere(p.to_owned()))
            .unwrap_or(SaveIntent::Beside);
        self.save_as(source, intent, &AtomicBool::new(false))
            .map(|s| s.path)
    }
    pub fn save_as<Q>(
        &self,
        source: &Photo<Q>,
        intent: SaveIntent,
        cancel: &AtomicBool,
    ) -> Result<Saved, String> {
        check(cancel)?;
        self.belongs(source)?;
        if self.original {
            if !matches!(intent, SaveIntent::Beside) {
                return Err("A new copy requires Fresh copy.".into());
            }
            let _input = lock_source(source, false, cancel)?;
            check(cancel)?;
            return Ok(Saved {
                path: source.path.clone(),
                recovery: None,
                reused: true,
            });
        }
        if self.bytes.is_empty()
            || !self.request.accepts(self.bytes.len())
            || self.size != self.bytes.len()
        {
            return Err("Size check failed.".into());
        }
        let input = lock_source(source, matches!(&intent, SaveIntent::Replace(_)), cancel)?;
        if let SaveIntent::Replace(approval) = &intent
            && (self.format != source.format
                || !self.format.matches(&source.path)
                || approval.path != source.path
                || approval.source != source.hash
                || approval.recipe != self.recipe
                || !approval.generation.ptr_eq(&Arc::downgrade(&self.bytes))
                || approval.key != file_key(&input)?
                || approval.output != <[u8; 32]>::from(Sha256::digest(&*self.bytes)))
        {
            return Err("Confirm this specific replacement again.".into());
        }
        let dest = if let SaveIntent::Elsewhere(p) = &intent {
            if !self.format.matches(p)
                || p.file_name()
                    .is_none_or(|s| s.to_string_lossy().contains(':'))
            {
                return Err(format!("Choose a new .{} filename.", self.format.ext()));
            }
            Some(std::path::absolute(p).map_err(|_| "Check the destination path.")?)
        } else {
            None
        };
        let dir = dest
            .as_ref()
            .unwrap_or(&source.path)
            .parent()
            .ok_or("Choose a folder.")?;
        let mut stage = Staging::prepare(dir, &self.bytes, cancel)?;
        self.verify(&stage.file, cancel)?;
        check(cancel)?;
        if let SaveIntent::Replace(_) = intent {
            return self.replace_verified(&input, &source.path, stage, cancel);
        }
        for i in 1..=10000 {
            check(cancel)?;
            let path = dest
                .clone()
                .unwrap_or_else(|| dir.join(self.suggested(&source.path, i)));
            match stage.commit(&path) {
                Ok(()) => {
                    // A cancellation after commit must not interrupt either
                    // the final verification or recovery.
                    if let Err(error) = self.verify(&stage.file, &AtomicBool::new(false)) {
                        return Err(if stage.discard().is_ok() {
                            "Verification failed. The failed copy was removed.".into()
                        } else {
                            error
                        });
                    }
                    return Ok(Saved {
                        path,
                        recovery: None,
                        reused: false,
                    });
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists || path.exists() => {
                    if dest.is_some() {
                        return Err("File exists. Choose a new name.".into());
                    }
                }
                Err(_) => return Err("Could not finish saving here. Try Save elsewhere.".into()),
            }
        }
        Err("Too many copies. Choose a new filename.".into())
    }

    fn replace_verified(
        &self,
        input: &File,
        path: &Path,
        mut stage: Staging,
        cancel: &AtomicBool,
    ) -> Result<Saved, String> {
        let recovery = reserve_original(input, path, cancel)?;
        // Commit boundary. Later cancellation cannot interrupt recovery or
        // report a successful replacement as cancelled.
        if stage.commit(path).is_err() {
            return Err(restore(input, path, &recovery));
        }
        if self.verify(&stage.file, &AtomicBool::new(false)).is_err() {
            if stage.discard().is_ok() {
                return Err(restore(input, path, &recovery));
            }
            return Err(format!(
                "Verification failed. Recover the original from {}.",
                recovery.display()
            ));
        }
        Ok(Saved {
            path: path.to_owned(),
            recovery: Some(recovery),
            reused: false,
        })
    }
}
fn reserve_original(f: &File, path: &Path, cancel: &AtomicBool) -> Result<PathBuf, String> {
    let name: String = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .chars()
        .take(88)
        .collect();
    let ext = path
        .extension()
        .ok_or("Check the extension.")?
        .to_string_lossy();
    for i in 1..=1000 {
        check(cancel)?;
        let suffix = if i == 1 {
            String::new()
        } else {
            format!(" ({i})")
        };
        let recovery = path.with_file_name(format!("{name}-original{suffix}.{ext}"));
        match rename_open(f, &recovery) {
            Ok(()) => return Ok(recovery),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists || recovery.exists() => continue,
            Err(_) => break,
        }
    }
    Err("Cannot reserve a recovery file. The original is unchanged.".into())
}
fn restore(f: &File, path: &Path, recovery: &Path) -> String {
    if rename_open(f, path).is_ok() {
        "Replacement failed. Restored the original.".into()
    } else {
        format!(
            "Replacement stopped. Your original is safe at {}.",
            recovery.display()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Format, Request, test_dir};
    use std::{fs, process::Command, sync::Barrier};

    fn fixture() -> (PathBuf, Photo, Proof) {
        let dir = test_dir("save-private");
        let path = dir.join("कट 01 & 漢字.png");
        let image = image::RgbImage::from_fn(113, 71, |x, y| {
            image::Rgb([(x * y) as u8, x as u8, y as u8])
        });
        image.save(&path).unwrap();
        let src = Photo::open(&path).unwrap();
        let proof = src
            .fit(
                Request {
                    fresh: true,
                    format: Some(Format::Png),
                    max_width: Some(51),
                    ..Default::default()
                },
                &AtomicBool::new(false),
            )
            .unwrap();
        assert_ne!(fs::read(&path).unwrap(), proof.bytes().unwrap());
        (dir, src, proof)
    }
    fn approval(src: &Photo, proof: &Proof) -> SaveIntent {
        SaveIntent::Replace(proof.confirm_replacement(src).unwrap())
    }
    #[test]
    fn input_guard_and_exclusive_output_ceiling_are_independent() {
        let (dir, src, mut proof) = fixture();
        let path = dir.join("guard.png");
        let running = AtomicBool::new(false);
        let bytes = proof.bytes().unwrap().to_vec();
        let n = bytes.len();
        fs::write(&path, &bytes).unwrap();
        assert_eq!(read_limited(&path, n, &running).unwrap(), bytes);
        assert!(read_limited(&path, n - 1, &running).is_err());
        assert!(!proof.exceeds_input_limit());
        proof.verify_saved(&path, &running).unwrap();
        assert!(proof.verify_saved(&path, &AtomicBool::new(true)).is_err());
        let f = File::open(&path).unwrap();
        proof.request.ceiling = n;
        assert!(proof.verify(&f, &running).is_err());
        proof.request.ceiling = n + 1;
        proof.verify(&f, &running).unwrap();
        drop(f);
        assert!(Pixels::decode_output(&bytes, n, &running).is_err());
        assert!(
            Pixels::decode_output(&bytes, crate::limits::OUTPUT_CEILING_MAX + 1, &running).is_err()
        );
        assert!(src.unchanged());
    }
    #[test]
    fn verification_checks_length_final_chunk_and_the_encoded_proof() {
        let (dir, src, proof) = fixture();
        let path = dir.join("saved.png");
        let running = AtomicBool::new(false);
        let mut bytes = proof.bytes().unwrap().to_vec();
        fs::write(&path, &bytes[..bytes.len() - 1]).unwrap();
        assert!(proof.verify_saved(&path, &running).is_err());
        bytes.push(0);
        fs::write(&path, &bytes).unwrap();
        assert!(proof.verify_saved(&path, &running).is_err());
        bytes.pop();
        *bytes.last_mut().unwrap() ^= 1;
        fs::write(&path, &bytes).unwrap();
        assert!(proof.verify_saved(&path, &running).is_err());
        assert!(src.unchanged());
    }
    fn count(dir: &Path) -> usize {
        let paths = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect::<Vec<_>>();
        assert!(
            !paths
                .iter()
                .any(|p| p.extension().is_some_and(|e| e == "tmp")),
            "{paths:?}"
        );
        paths.len()
    }

    #[test]
    fn explicit_same_format_replacement_preserves_recovery_and_neighbors() {
        let (dir, src, proof) = fixture();
        let old = fs::read(&src.path).unwrap();
        let other = dir.join("कट 01 & 漢字-original.png");
        fs::write(&other, b"unrelated backup").unwrap();
        let cancel = AtomicBool::new(false);
        assert!(proof.save(&src, Some(&src.path)).is_err());
        let saved = proof
            .save_as(&src, approval(&src, &proof), &cancel)
            .unwrap();
        assert_eq!(saved.path, src.path);
        assert!(!saved.reused);
        let recovery = saved.recovery.unwrap();
        assert_eq!(recovery, dir.join("कट 01 & 漢字-original (2).png"));
        assert_eq!(fs::read(&recovery).unwrap(), old);
        assert_eq!(fs::read(&other).unwrap(), b"unrelated backup");
        assert_eq!(fs::read(&src.path).unwrap(), proof.bytes().unwrap());
        assert_eq!(Photo::open(&src.path).unwrap().pixels, proof.pixels);
        assert!(proof.confirm_replacement(&src).is_err());
        assert_eq!(count(&dir), 3);
    }

    #[test]
    fn only_this_source_and_proof_can_use_consent() {
        let (dir, src, proof) = fixture();
        let cancel = AtomicBool::new(false);
        let same = src.fit(proof.request, &cancel).unwrap();
        assert_eq!(proof.bytes(), same.bytes());
        assert!(same.save_as(&src, approval(&src, &proof), &cancel).is_err());
        let mut changed = proof.request;
        changed.max_width = Some(49);
        assert!(
            src.fit(changed, &cancel)
                .unwrap()
                .save_as(&src, approval(&src, &proof), &cancel)
                .is_err()
        );
        let approved = approval(&src, &proof);
        let previous = dir.join("old.png");
        fs::rename(&src.path, &previous).unwrap();
        fs::copy(&previous, &src.path).unwrap();
        // A different file object at the same path happens to have identical bytes.
        assert!(src.unchanged());
        assert!(proof.save_as(&src, approved, &cancel).is_err());
        assert!(src.unchanged());
        let approved = approval(&src, &proof);
        let mut altered = fs::read(&src.path).unwrap();
        altered[9] ^= 1;
        fs::write(&src.path, &altered).unwrap();
        assert!(proof.save_as(&src, approved, &cancel).is_err());
        assert_eq!(fs::read(&src.path).unwrap(), altered);
        assert_eq!(count(&dir), 2);
    }

    #[test]
    fn format_extension_and_reuse_cannot_authorize_replacement() {
        let (dir, src, proof) = fixture();
        let cancel = AtomicBool::new(false);
        let original = src.fit(Request::default(), &cancel).unwrap();
        assert!(original.original && original.confirm_replacement(&src).is_err());
        let jpeg = src
            .fit(
                Request {
                    format: Some(Format::Jpg),
                    ..Default::default()
                },
                &cancel,
            )
            .unwrap();
        assert!(jpeg.confirm_replacement(&src).is_err());
        assert!(proof.save(&src, Some(&dir.join("wrong.jpeg"))).is_err());
        assert!(
            proof
                .save(&src, Some(&dir.join("other.png:side.png")))
                .is_err()
        );
        let fake = dir.join("renamed-to-jpeg.jpeg");
        fs::copy(&src.path, &fake).unwrap();
        let mislabeled = Photo::open(&fake).unwrap();
        let png = mislabeled.fit(proof.request, &cancel).unwrap();
        assert!(png.confirm_replacement(&mislabeled).is_err());
        assert!(src.unchanged() && mislabeled.unchanged());
        assert_eq!(count(&dir), 2);
    }

    #[test]
    fn lock_read_only_and_cancel_leave_only_source() {
        let (dir, src, proof) = fixture();
        let cancel = AtomicBool::new(false);
        let consent = approval(&src, &proof);
        {
            let _locked = OpenOptions::new()
                .read(true)
                .share_mode(0)
                .open(&src.path)
                .unwrap();
            assert!(proof.save_as(&src, consent, &cancel).is_err());
            assert!(proof.save(&src, None).is_err());
        }
        let consent = approval(&src, &proof);
        let perms = fs::metadata(&src.path).unwrap().permissions();
        let mut read_only = perms.clone();
        read_only.set_readonly(true);
        fs::set_permissions(&src.path, read_only).unwrap();
        let result = proof.save_as(&src, consent, &cancel);
        fs::set_permissions(&src.path, perms).unwrap();
        assert!(result.is_err());
        let input = lock_source(&src, true, &cancel).unwrap();
        let stage = Staging::prepare(&dir, proof.bytes().unwrap(), &cancel).unwrap();
        proof.verify(&stage.file, &cancel).unwrap();
        cancel.store(true, Ordering::Release);
        assert!(
            proof
                .replace_verified(&input, &src.path, stage, &cancel)
                .is_err()
        );
        drop(input);
        assert!(src.unchanged());
        assert_eq!(count(&dir), 1);
    }

    #[test]
    fn failure_during_commit_restores_original() {
        let (dir, src, proof) = fixture();
        let cancel = AtomicBool::new(false);
        let input = lock_source(&src, true, &cancel).unwrap();
        // A handle without DELETE access reproduces a denied rename after
        // the original was moved. The test handle must remain untouched.
        let neighbor = dir.join("other.png");
        fs::write(&neighbor, proof.bytes().unwrap()).unwrap();
        let stage = Staging {
            file: File::open(&neighbor).unwrap(),
            committed: false,
        };
        proof.verify(&stage.file, &cancel).unwrap();
        let error = proof
            .replace_verified(&input, &src.path, stage, &cancel)
            .unwrap_err();
        assert!(error.contains("Restored"), "{error}");
        drop(input);
        assert!(src.unchanged());
        assert_eq!(fs::read(&neighbor).unwrap(), proof.bytes().unwrap());
        assert_eq!(count(&dir), 2);
    }

    #[test]
    fn failed_final_verification_rolls_back_by_handle() {
        let (dir, src, proof) = fixture();
        let cancel = AtomicBool::new(false);
        let input = lock_source(&src, true, &cancel).unwrap();
        let stage = Staging::prepare(&dir, proof.bytes().unwrap(), &cancel).unwrap();
        proof.verify(&stage.file, &cancel).unwrap();
        // Mimic a short write detected only when verifying the renamed file.
        stage.file.set_len(10).unwrap();
        let error = proof
            .replace_verified(&input, &src.path, stage, &cancel)
            .unwrap_err();
        assert!(error.contains("Restored"), "{error}");
        drop(input);
        assert!(src.unchanged());
        assert_eq!(count(&dir), 1);
    }

    #[test]
    fn competing_writer_during_restore_keeps_both_files() {
        let (dir, src, _) = fixture();
        let before = fs::read(&src.path).unwrap();
        let cancel = AtomicBool::new(false);
        let input = lock_source(&src, true, &cancel).unwrap();
        let recovery = reserve_original(&input, &src.path, &cancel).unwrap();
        fs::write(&src.path, b"arrived during the rename").unwrap();
        let message = restore(&input, &src.path, &recovery);
        assert!(message.contains(&recovery.display().to_string()));
        drop(input);
        assert_eq!(fs::read(&recovery).unwrap(), before);
        assert_eq!(fs::read(&src.path).unwrap(), b"arrived during the rename");
        assert_eq!(count(&dir), 2);
    }

    #[test]
    fn simultaneous_replacements_commit_once() {
        let (dir, src, proof) = fixture();
        let before = fs::read(&src.path).unwrap();
        let barrier = Barrier::new(2);
        let cancel = AtomicBool::new(false);
        let run = |intent| {
            barrier.wait();
            proof.save_as(&src, intent, &cancel)
        };
        let a = approval(&src, &proof);
        let b = approval(&src, &proof);
        let [left, right] = std::thread::scope(|scope| {
            let one = scope.spawn(|| run(a));
            let two = scope.spawn(|| run(b));
            [one.join().unwrap(), two.join().unwrap()]
        });
        assert_ne!(left.is_ok(), right.is_ok());
        let recovery = left.or(right).unwrap().recovery.unwrap();
        assert_eq!(fs::read(recovery).unwrap(), before);
        assert_eq!(fs::read(&src.path).unwrap(), proof.bytes().unwrap());
        assert_eq!(count(&dir), 2);
    }

    #[test]
    fn interrupted_staging_is_removed() {
        use std::os::windows::process::CommandExt;
        const FLAG: &str = "IMAGEIN_STORE_TEST_CHILD";
        if std::env::var_os(FLAG).is_some() {
            let dir = std::env::current_dir().unwrap();
            assert_eq!(fs::read(dir.join("sentinel")).unwrap(), b"owned fixture");
            let stage =
                Staging::prepare(&dir, b"not a finished export", &AtomicBool::new(false)).unwrap();
            std::mem::forget(stage);
            // Skip Rust destructors. Only Windows can clean up the staging handle.
            std::process::exit(73);
        }
        let dir = test_dir("interrupt");
        fs::write(dir.join("sentinel"), b"owned fixture").unwrap();
        let child = Command::new(std::env::current_exe().unwrap())
            .arg("--exact")
            .arg("store::tests::interrupted_staging_is_removed")
            .env(FLAG, "1")
            .current_dir(&dir)
            .creation_flags(0x08000000)
            .output()
            .unwrap();
        assert_eq!(
            child.status.code(),
            Some(73),
            "{}",
            String::from_utf8_lossy(&child.stderr)
        );
        assert_eq!(fs::read(dir.join("sentinel")).unwrap(), b"owned fixture");
        assert_eq!(count(&dir), 1);
    }
}
