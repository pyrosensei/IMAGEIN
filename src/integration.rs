//! Explicit per-user classic shell verb. No default handler, shell DLL,
//! service, elevation, startup entry or live registry access during tests.
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
};

const OWNER: &str = "IMAGEIN.Owner";
const NAME: &str = "Resize with IMAGEIN…";
const PREFIX: &str = "imagein-explorer-v1/";
const EXTENSIONS: [&str; 4] = [".jpg", ".jpeg", ".png", ".webp"];

fn root(ext: &str) -> String {
    format!(r"Software\Classes\SystemFileAssociations\{ext}\shell\IMAGEIN.Resize")
}
fn legacy_command(ext: &str) -> String {
    format!(r"Software\Classes\SystemFileAssociations\{ext}\shell\Fits.Resize\command")
}
fn ensure_safe(path: &Path) -> Result<&str, String> {
    let value = path
        .to_str()
        .ok_or("Choose a standard Unicode folder for IMAGEIN.")?;
    if !path.is_absolute() || value.contains(['"', '%', '\0']) {
        return Err("The local app data path cannot be quoted safely.".into());
    }
    Ok(value)
}
fn command(exe: &Path) -> Result<String, String> {
    Ok(format!(
        "\"{}\" --portable --quick \"%1\"",
        ensure_safe(exe)?
    ))
}
fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn installed(dir: &Path, hash: &str) -> PathBuf {
    dir.join(hash).join("IMAGEIN.exe")
}
fn hash_of(marker: &str) -> Option<&str> {
    marker
        .strip_prefix(PREFIX)
        .filter(|s| s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit()))
}

trait Registry {
    fn get(&self, key: &str, name: &str) -> io::Result<Option<String>>;
    fn occupied(&self, key: &str) -> io::Result<bool>;
    fn put(&mut self, key: &str, name: &str, value: &str) -> io::Result<()>;
    fn remove(&mut self, key: &str, name: &str) -> io::Result<()>;
    fn prune(&mut self, key: &str) -> io::Result<()>;
}
#[cfg(windows)]
struct Live(winreg::RegKey);
#[cfg(windows)]
fn optional<T>(r: io::Result<T>) -> io::Result<Option<T>> {
    match r {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        other => other.map(Some),
    }
}
#[cfg(windows)]
impl Registry for Live {
    fn get(&self, k: &str, n: &str) -> io::Result<Option<String>> {
        optional(self.0.open_subkey(k).and_then(|key| key.get_value(n)))
    }
    fn occupied(&self, k: &str) -> io::Result<bool> {
        let Some(key) = optional(self.0.open_subkey(k))? else {
            return Ok(false);
        };
        Ok(key.enum_keys().next().is_some() || key.enum_values().next().is_some())
    }
    fn put(&mut self, k: &str, n: &str, v: &str) -> io::Result<()> {
        self.0.create_subkey(k)?.0.set_value(n, &v)
    }
    fn remove(&mut self, k: &str, n: &str) -> io::Result<()> {
        use winreg::enums::KEY_SET_VALUE;
        optional(
            self.0
                .open_subkey_with_flags(k, KEY_SET_VALUE)
                .and_then(|key| key.delete_value(n)),
        )?;
        Ok(())
    }
    fn prune(&mut self, k: &str) -> io::Result<()> {
        if !self.occupied(k)? {
            optional(self.0.delete_subkey(k))?;
        }
        Ok(())
    }
}

fn stage(dir: &Path, src: &Path) -> Result<(String, PathBuf), String> {
    let bytes = fs::read(src).map_err(|_| "Cannot read this build.")?;
    let hash = digest(&bytes);
    let dst = installed(dir, &hash);
    ensure_safe(&dst)?;
    let folder = dst.parent().unwrap();
    fs::create_dir_all(folder).map_err(|_| "Cannot create the IMAGEIN Explorer folder.")?;
    if !dst.exists() {
        use std::io::Write;
        let mut file = fs::File::create_new(&dst)
            .map_err(|_| "Cannot install the Explorer copy. Check permissions.")?;
        if file
            .write_all(&bytes)
            .and_then(|_| file.sync_all())
            .is_err()
        {
            drop(file);
            let _ = fs::remove_file(&dst);
            return Err("Could not finish installing the Explorer copy.".into());
        }
    }
    if !fs::read(&dst).is_ok_and(|data| data == bytes) {
        return Err(
            "The existing Explorer copy differs. Move it aside before repairing IMAGEIN.".into(),
        );
    }
    Ok((hash, dst))
}

/// Only attempt to retire an exact content-addressed executable. Never delete
/// unrelated files or even a modified binary. Removing a folder requires it
/// to be empty. A running (locked) copy can be removed manually after exit.
fn retire(dir: &Path, hash: &str) -> bool {
    let exe = installed(dir, hash);
    if !exe.exists() {
        return true;
    }
    if fs::read(&exe).is_ok_and(|data| digest(&data) == hash) && fs::remove_file(&exe).is_ok() {
        let _ = fs::remove_dir(exe.parent().unwrap());
        let _ = fs::remove_dir(dir);
        return true;
    }
    false
}
fn registry_err(e: io::Error) -> String {
    format!("Could not update File Explorer. {e}")
}

type Field = (String, &'static str, String);

fn fields(key: &str, exe: &Path) -> Result<[Field; 4], String> {
    Ok([
        (key.into(), "", NAME.into()),
        (key.into(), "Icon", format!("\"{}\",0", ensure_safe(exe)?)),
        (key.into(), "MultiSelectModel", "Single".into()),
        (format!(r"{key}\command"), "", command(exe)?),
    ])
}

// Only the exact prior v1 value for the same marked copy is eligible.
// Never normalize extra arguments, whitespace, casing or other paths.
fn owned_value(actual: &str, expected: &str, field: &str, key: &str, exe: &Path) -> bool {
    actual == expected
        || (field == format!(r"{key}\command")
            && actual == format!("\"{}\" --quick \"%1\"", exe.display()))
}

/// Check all extensions before staging a build or changing any values.
/// The legacy verb is read only on enable. It is never an ownership claim.
fn preflight(
    reg: &impl Registry,
    dir: &Path,
    enable: bool,
) -> Result<Vec<(String, String)>, String> {
    let mut owned = Vec::new();
    for ext in EXTENSIONS {
        if enable
            && reg
                .get(&legacy_command(ext), "")
                .map_err(registry_err)?
                .is_some_and(|cmd| !cmd.trim().is_empty())
        {
            return Err(format!(
                "The old Fits command is still installed for {ext}. Open the old Fits build and remove its Explorer command before enabling IMAGEIN. No changes made."
            ));
        }
        let key = root(ext);
        let marker = reg.get(&key, OWNER).map_err(registry_err)?;
        if let Some(hash) = marker.as_deref().and_then(hash_of) {
            // Repair missing fields, but never overwrite a customized verb.
            let exe = installed(dir, hash);
            for (k, name, expected) in fields(&key, &exe)? {
                if reg
                    .get(&k, name)
                    .map_err(registry_err)?
                    .is_some_and(|value| !owned_value(&value, &expected, &k, &key, &exe))
                {
                    return Err(format!(
                        "The {ext} IMAGEIN command was modified. No changes made."
                    ));
                }
            }
            owned.push((key, hash.to_owned()));
        } else if enable && reg.occupied(&key).map_err(registry_err)? {
            return Err(format!(
                "A different command already uses the {ext} IMAGEIN key. No changes made."
            ));
        }
    }
    Ok(owned)
}

fn apply(reg: &mut impl Registry, dir: &Path, source: Option<&Path>) -> Result<String, String> {
    let owned = preflight(reg, dir, source.is_some())?;
    let mut old: BTreeSet<_> = owned.iter().map(|(_, hash)| hash.clone()).collect();
    let result = if let Some(src) = source {
        let (hash, dst) = stage(dir, src)?;
        let marker = format!("{PREFIX}{hash}");
        for ext in EXTENSIONS {
            let key = root(ext);
            reg.put(&key, OWNER, &marker).map_err(registry_err)?;
            for (k, name, value) in fields(&key, &dst)? {
                reg.put(&k, name, &value).map_err(registry_err)?;
            }
        }
        old.remove(&hash);
        "Added for this user. On Windows 11, look in Show more options."
    } else {
        for (key, hash) in owned {
            let cmd = format!(r"{key}\command");
            let exe = installed(dir, &hash);
            for (k, name, expected) in fields(&key, &exe)? {
                if reg
                    .get(&k, name)
                    .map_err(registry_err)?
                    .is_some_and(|v| owned_value(&v, &expected, &k, &key, &exe))
                {
                    reg.remove(&k, name).map_err(registry_err)?;
                }
            }
            reg.prune(&cmd).map_err(registry_err)?;
            reg.remove(&key, OWNER).map_err(registry_err)?;
            reg.prune(&key).map_err(registry_err)?;
        }
        "Removed the IMAGEIN command for this user."
    };
    let mut clean = true;
    for hash in old {
        clean &= retire(dir, &hash);
    }
    if clean {
        Ok(result.into())
    } else {
        Ok(format!(
            "{result}\nA copy was in use or modified. After closing IMAGEIN, check {}.",
            dir.display()
        ))
    }
}

/// Called only from an explicit, confirmed action in the application.
#[cfg(windows)]
pub fn change(enable: bool) -> Result<String, String> {
    use windows_sys::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};
    let folder =
        PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("Cannot find Local App Data.")?)
            .join(r"IMAGEIN\Explorer");
    let exe = std::env::current_exe().map_err(|_| "Cannot locate this executable.")?;
    let mut live = Live(winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER));
    let result = apply(&mut live, &folder, enable.then_some(exe.as_path()));
    // SAFETY: SHCNE_ASSOCCHANGED takes no item pointers.
    unsafe {
        SHChangeNotify(
            SHCNE_ASSOCCHANGED as i32,
            SHCNF_IDLIST,
            std::ptr::null(),
            std::ptr::null(),
        )
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    #[derive(Default)]
    struct Fixture(BTreeMap<(String, String), String>);
    impl Registry for Fixture {
        fn get(&self, k: &str, n: &str) -> io::Result<Option<String>> {
            Ok(self.0.get(&(k.into(), n.into())).cloned())
        }
        fn occupied(&self, k: &str) -> io::Result<bool> {
            Ok(self
                .0
                .keys()
                .any(|(key, _)| key == k || key.starts_with(&format!(r"{k}\"))))
        }
        fn put(&mut self, k: &str, n: &str, v: &str) -> io::Result<()> {
            self.0.insert((k.into(), n.into()), v.into());
            Ok(())
        }
        fn remove(&mut self, k: &str, n: &str) -> io::Result<()> {
            self.0.remove(&(k.into(), n.into()));
            Ok(())
        }
        fn prune(&mut self, _: &str) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn legacy_command_blocks_enable_only() {
        let dir = Path::new("unused");
        for ext in EXTENSIONS {
            let mut reg = Fixture::default();
            let cmd = legacy_command(ext);
            reg.put(&cmd, "", r#""old build.exe" --quick "%1""#)
                .unwrap();
            let before = reg.0.clone();
            let error = apply(&mut reg, dir, Some(Path::new("unused.exe"))).unwrap_err();
            assert!(error.contains(ext) && error.contains("old Fits build"));
            apply(&mut reg, dir, None).unwrap();
            assert_eq!(reg.0, before);
            reg.remove(&cmd, "").unwrap();
            reg.put(&cmd, "Unrelated", "keep").unwrap();
            assert!(preflight(&reg, dir, true).unwrap().is_empty());
        }
    }

    #[test]
    fn only_imagein_owns_its_exact_marker_and_verb() {
        let dir = std::path::absolute("IMAGEIN/Explorer").unwrap();
        let key = root(".webp");
        let hash = digest(b"fixture");
        let exe = installed(&dir, &hash);
        assert!(key.ends_with(r"\shell\IMAGEIN.Resize"));
        assert_eq!(exe, dir.join(&hash).join("IMAGEIN.exe"));
        let mut reg = Fixture::default();
        reg.put(&key, "IMAGEIN.Owner", &format!("other/{hash}"))
            .unwrap();
        assert!(preflight(&reg, &dir, true).is_err());
        assert!(preflight(&reg, &dir, false).unwrap().is_empty());
        reg.put(
            &key,
            "IMAGEIN.Owner",
            &format!("imagein-explorer-v1/{hash}"),
        )
        .unwrap();
        // A partial install can be repaired. Unrelated values remain private
        // to their owner even when they share the same key.
        reg.put(&key, "Other", "keep").unwrap();
        assert_eq!(
            preflight(&reg, &dir, true).unwrap(),
            vec![(key.clone(), hash)]
        );
        for (k, name, value) in fields(&key, &exe).unwrap() {
            reg.put(&k, name, "modified").unwrap();
            let before = reg.0.clone();
            assert!(apply(&mut reg, &dir, Some(Path::new("unused.exe"))).is_err());
            assert!(apply(&mut reg, &dir, None).is_err());
            assert_eq!(reg.0, before);
            reg.put(&k, name, &value).unwrap();
        }
        assert_eq!(preflight(&reg, &dir, false).unwrap().len(), 1);
    }

    #[test]
    fn enable_repair_move_disable() {
        let dir = crate::test_dir("isolated explorer 测试");
        let install = dir.join("stable");
        let mut reg = Fixture::default();
        reg.put(r"Software\Classes\.jpg", "", "Unrelated Viewer")
            .unwrap();
        let first = dir.join("download (1).exe");
        fs::write(&first, b"fixture").unwrap();
        let dst = installed(&install, &digest(b"fixture"));
        for _ in 0..2 {
            apply(&mut reg, &install, Some(&first)).unwrap();
        }
        assert_eq!(reg.0.len(), 21);
        let key = root(".jpeg");
        assert_eq!(
            reg.get(&key, "").unwrap().as_deref(),
            Some("Resize with IMAGEIN…")
        );
        assert_eq!(
            reg.get(&format!(r"{key}\command"), "").unwrap().unwrap(),
            format!("\"{}\" --portable --quick \"%1\"", dst.display())
        );
        assert_eq!(
            reg.get(&key, "MultiSelectModel").unwrap().as_deref(),
            Some("Single")
        );
        let moved = dir.join("新 copy.exe");
        fs::rename(first, &moved).unwrap();
        assert!(dst.exists());
        fs::remove_file(&dst).unwrap();
        apply(&mut reg, &install, Some(&moved)).unwrap();
        assert_eq!(fs::read(&dst).unwrap(), b"fixture");
        fs::write(&moved, b"new version").unwrap();
        apply(&mut reg, &install, Some(&moved)).unwrap();
        assert!(!dst.exists());
        let current = installed(&install, &digest(b"new version"));
        assert!(current.exists());
        reg.put(&key, "Other", "keep").unwrap();
        for _ in 0..2 {
            apply(&mut reg, &install, None).unwrap();
        }
        assert!(!current.exists());
        assert!(moved.exists());
        assert_eq!(reg.0.len(), 2);
        assert_eq!(reg.get(&key, "Other").unwrap().as_deref(), Some("keep"));
    }
    #[test]
    fn exact_old_shell_command_upgrades_and_removes_without_claiming_variations() {
        let dir = crate::test_dir("prior command");
        let install = dir.join("helper");
        let src = dir.join("test app.exe");
        fs::write(&src, b"v1").unwrap();
        let mut reg = Fixture::default();
        let exe = installed(&install, &digest(b"v1"));
        let cmd = format!(r"{}\command", root(".png"));
        let prior = format!("\"{}\" --quick \"%1\"", exe.display());
        apply(&mut reg, &install, Some(&src)).unwrap();
        for other in [
            format!("{prior} --extra"),
            format!("\"{}\" --quick \"%1\"", src.display()),
        ] {
            reg.put(&cmd, "", &other).unwrap();
            let before = reg.0.clone();
            assert!(apply(&mut reg, &install, Some(&src)).is_err());
            assert!(apply(&mut reg, &install, None).is_err());
            assert_eq!(reg.0, before);
            assert!(exe.exists());
        }
        reg.put(&cmd, "", &prior).unwrap();
        apply(&mut reg, &install, Some(&src)).unwrap();
        assert_eq!(reg.get(&cmd, "").unwrap(), Some(command(&exe).unwrap()));
        reg.put(&cmd, "", &prior).unwrap();
        apply(&mut reg, &install, None).unwrap();
        assert!(reg.0.is_empty());
        assert!(!exe.exists());
    }
    #[test]
    fn foreign_key_not_claimed() {
        let path = crate::test_dir("foreign");
        let mut reg = Fixture::default();
        reg.put(&root(".png"), "", "another program").unwrap();
        assert!(apply(&mut reg, &path, Some(&path)).is_err());
        apply(&mut reg, &path, None).unwrap();
        assert_eq!(reg.0.len(), 1);
        assert!(!path.join("IMAGEIN.exe").exists());
        assert!(hash_of("imagein-explorer-v1/../../").is_none());
    }
}
