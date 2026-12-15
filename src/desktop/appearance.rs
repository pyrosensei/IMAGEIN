//! Only explicit selections are written. Independent values prevent an
//! older editor changing the accent from reverting a more recent theme.
use crate::{
    timing,
    view::{ACCENTS, THEMES},
};
use std::{
    env, fs,
    io::{self, Read, Write},
    path::PathBuf,
};

pub struct Preferences(Option<PathBuf>);

impl Preferences {
    pub fn current() -> Self {
        // Benchmark and QA builds can only use a deliberately isolated root.
        let root = if cfg!(any(test, feature = "qa")) || timing::enabled() {
            env::var_os("IMAGEIN_QA_PREFS")
        } else {
            env::var_os("LOCALAPPDATA")
        };
        Self(
            root.map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .map(|p| p.join("IMAGEIN").join("Appearance")),
        )
    }

    fn read(&self, key: &str, choices: &[&str]) -> Option<usize> {
        let mut name = String::new();
        fs::File::open(self.0.as_ref()?.join(key))
            .ok()?
            .take(32)
            .read_to_string(&mut name)
            .ok()?;
        choices.iter().position(|v| *v == name)
    }
    pub fn load(&self) -> (usize, usize) {
        (
            self.read("theme", &THEMES).unwrap_or_default(),
            self.read("accent", &ACCENTS).unwrap_or_default(),
        )
    }
    pub fn theme(&self, index: usize) -> io::Result<()> {
        self.write("theme", THEMES[index])
    }
    pub fn accent(&self, index: usize) -> io::Result<()> {
        self.write("accent", ACCENTS[index])
    }
    fn write(&self, key: &str, name: &str) -> io::Result<()> {
        let Some(root) = &self.0 else {
            return if cfg!(any(test, feature = "qa")) || timing::enabled() {
                Ok(())
            } else {
                Err(io::ErrorKind::NotFound.into())
            };
        };
        fs::create_dir_all(root)?;
        let temp = root.join(format!(
            ".{key}-{}-{}.tmp",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let mut file = fs::File::create_new(&temp)?;
        let result = file.write_all(name.as_bytes());
        drop(file);
        let result = result.and_then(|_| fs::rename(&temp, root.join(key)));
        if result.is_err() {
            let _ = fs::remove_file(&temp);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn saves_on_selection_and_never_replays_stale_fields() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("appearance-test-{}", std::process::id()));
        let early = Preferences(Some(dir.clone()));
        let later = Preferences(Some(dir.clone()));
        assert_eq!(early.load(), (0, 0));
        assert!(!dir.exists());
        for i in 0..THEMES.len() {
            later.theme(i).unwrap();
            for j in 0..ACCENTS.len() {
                early.accent(j).unwrap();
                assert_eq!(Preferences(Some(dir.clone())).load(), (i, j));
            }
        }
        drop(early);
        assert_eq!(later.load(), (2, 3));
        fs::write(dir.join("theme"), "future").unwrap();
        assert_eq!(later.load(), (0, 3));
        fs::write(dir.join("accent"), [0xff]).unwrap();
        assert_eq!(later.load(), (0, 0));
        for name in ["theme", "accent"] {
            fs::remove_file(dir.join(name)).unwrap();
        }
        fs::remove_dir(dir).unwrap();
    }
}
