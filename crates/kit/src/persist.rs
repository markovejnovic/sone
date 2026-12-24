use std::{
    fs,
    io::{self, Write as _},
    path::{Path, PathBuf},
};

use atomic_write_file::AtomicWriteFile;
use gpui::{Pixels, Size, px, size};
use serde::{Deserialize, Serialize};

pub const VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Saved {
    pub version: u32,
    pub width: f32,
    pub height: f32,
    pub room: Option<String>,
}

impl Saved {
    #[must_use]
    pub fn new(size: Size<Pixels>) -> Self {
        Self {
            version: VERSION,
            width: f32::from(size.width),
            height: f32::from(size.height),
            room: None,
        }
    }

    #[must_use]
    pub const fn size(&self) -> Size<Pixels> {
        size(px(self.width), px(self.height))
    }
}

#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    #[error("failed to read {}: {source}", path.display())]
    Read { path: PathBuf, source: io::Error },
    #[error("{} is not a dial state file: {source}", path.display())]
    Parse {
        path: PathBuf,
        source: serde_json::Error,
    },
    #[error("{} has version {found}; this build reads version {VERSION}", path.display())]
    Version { path: PathBuf, found: u32 },
}

#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    #[error("failed to create {}: {source}", path.display())]
    CreateDir { path: PathBuf, source: io::Error },
    #[error("failed to write {}: {source}", path.display())]
    Write { path: PathBuf, source: io::Error },
    #[error("failed to encode the dial state: {0}")]
    Encode(#[source] serde_json::Error),
}

#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    #[error(transparent)]
    Load(#[from] LoadError),
    #[error(transparent)]
    Save(#[from] SaveError),
}

#[cfg(target_os = "android")]
static DATA_DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

#[cfg(target_os = "android")]
pub fn set_data_dir(dir: PathBuf) {
    let _ = DATA_DIR.set(dir);
}

#[must_use]
pub fn path() -> Option<PathBuf> {
    #[cfg(target_os = "android")]
    let dir = DATA_DIR.get()?;
    #[cfg(not(target_os = "android"))]
    let dir = dirs::data_dir()?;
    Some(dir.join("dial").join("state.json"))
}

pub fn load_from(path: &Path) -> Result<Option<Saved>, LoadError> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(source) => {
            return Err(LoadError::Read {
                path: path.to_path_buf(),
                source,
            });
        }
    };
    let saved: Saved = serde_json::from_str(&text).map_err(|source| LoadError::Parse {
        path: path.to_path_buf(),
        source,
    })?;
    if saved.version != VERSION {
        return Err(LoadError::Version {
            path: path.to_path_buf(),
            found: saved.version,
        });
    }
    Ok(Some(saved))
}

pub fn save_to(path: &Path, saved: &Saved) -> Result<(), SaveError> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|source| SaveError::CreateDir {
            path: dir.to_path_buf(),
            source,
        })?;
    }
    let json = serde_json::to_vec_pretty(saved).map_err(SaveError::Encode)?;
    let write = |source| SaveError::Write {
        path: path.to_path_buf(),
        source,
    };
    let mut file = AtomicWriteFile::open(path).map_err(write)?;
    file.write_all(&json).map_err(write)?;
    file.commit().map_err(write)
}

pub fn update_at(
    path: &Path,
    fallback: Size<Pixels>,
    change: impl FnOnce(&mut Saved),
) -> Result<(), UpdateError> {
    let mut saved = load_from(path)?.unwrap_or_else(|| Saved::new(fallback));
    change(&mut saved);
    save_to(path, &saved)?;
    Ok(())
}

#[must_use]
pub fn load() -> Option<Saved> {
    let path = path()?;
    load_from(&path)
        .inspect_err(|err| log::warn!("{err}; starting from the defaults"))
        .ok()
        .flatten()
}

pub fn update(change: impl FnOnce(&mut Saved)) {
    let Some(path) = path() else {
        log::warn!("no data directory; the window size and room are not remembered");
        return;
    };
    if let Err(err) = update_at(&path, crate::shell::DEFAULT_SIZE, change) {
        log::warn!("{err}; the window size and room are not remembered");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::{fixture, rstest};

    struct TempDir(PathBuf);

    impl TempDir {
        fn file(&self) -> PathBuf {
            self.0.join("dial").join("state.json")
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[fixture]
    fn dir() -> TempDir {
        use std::sync::atomic::{AtomicU32, Ordering};
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "dial-kit-persist-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }

    fn saved() -> Saved {
        Saved {
            version: VERSION,
            width: 340.,
            height: 600.,
            room: Some("RINCON_02AABBCC411001400".into()),
        }
    }

    #[rstest]
    fn saved_state_round_trips(dir: TempDir) {
        save_to(&dir.file(), &saved()).unwrap();
        assert_eq!(load_from(&dir.file()).unwrap(), Some(saved()));
    }

    #[rstest]
    fn nothing_saved_is_none_not_an_error(dir: TempDir) {
        assert!(load_from(&dir.file()).unwrap().is_none());
    }

    #[rstest]
    #[case::not_json("{ width: 320")]
    #[case::missing_field(r#"{"version":1,"width":320}"#)]
    fn corrupt_file_is_a_parse_error(dir: TempDir, #[case] text: &str) {
        fs::create_dir_all(dir.file().parent().unwrap()).unwrap();
        fs::write(dir.file(), text).unwrap();
        assert!(matches!(
            load_from(&dir.file()),
            Err(LoadError::Parse { .. })
        ));
    }

    #[rstest]
    fn other_version_is_refused(dir: TempDir) {
        save_to(
            &dir.file(),
            &Saved {
                version: 2,
                ..saved()
            },
        )
        .unwrap();
        assert!(matches!(
            load_from(&dir.file()),
            Err(LoadError::Version { found: 2, .. })
        ));
    }

    #[rstest]
    fn update_keeps_the_other_fields(dir: TempDir) {
        save_to(&dir.file(), &saved()).unwrap();
        update_at(&dir.file(), crate::shell::DEFAULT_SIZE, |s| {
            s.width = 300.;
            s.height = 480.;
        })
        .unwrap();
        update_at(&dir.file(), crate::shell::DEFAULT_SIZE, |s| {
            s.room = Some("RINCON_KITCHEN".into());
        })
        .unwrap();
        assert_eq!(
            load_from(&dir.file()).unwrap(),
            Some(Saved {
                version: VERSION,
                width: 300.,
                height: 480.,
                room: Some("RINCON_KITCHEN".into()),
            })
        );
    }

    #[rstest]
    fn update_starts_from_the_fallback_size(dir: TempDir) {
        update_at(&dir.file(), crate::shell::DEFAULT_SIZE, |s| {
            s.room = Some("RINCON_KITCHEN".into());
        })
        .unwrap();
        let saved = load_from(&dir.file()).unwrap().unwrap();
        assert_eq!(saved.size(), crate::shell::DEFAULT_SIZE);
    }
}
