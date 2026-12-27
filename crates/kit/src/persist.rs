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
    /// Whether the app is an icon in the menu bar or notification area instead of the Dock or
    /// taskbar.
    #[serde(default)]
    pub status_icon: bool,
    /// Whether a Sone that no store updates replaces itself with newer releases.
    #[serde(default = "on")]
    pub automatic_updates: bool,
    /// The newer version that last failed to install. On Mac that happens as Sone quits, too late
    /// to tell the user.
    #[serde(default)]
    pub failed_update: Option<String>,
}

const fn on() -> bool {
    true
}

impl Saved {
    #[must_use]
    pub fn new(size: Size<Pixels>) -> Self {
        Self {
            version: VERSION,
            width: f32::from(size.width),
            height: f32::from(size.height),
            room: None,
            status_icon: false,
            automatic_updates: on(),
            failed_update: None,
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
    #[error("{} is not a Sone state file: {source}", path.display())]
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
    #[error("failed to encode the Sone state: {0}")]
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
    Some(dir.join("sone").join("state.json"))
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
    use tempfile::TempDir;

    #[fixture]
    fn dir() -> TempDir {
        tempfile::tempdir().unwrap()
    }

    fn file(dir: &TempDir) -> PathBuf {
        dir.path().join("sone").join("state.json")
    }

    fn saved() -> Saved {
        Saved {
            version: VERSION,
            width: 340.,
            height: 600.,
            room: Some("RINCON_02AABBCC411001400".into()),
            status_icon: true,
            automatic_updates: false,
            failed_update: Some("1.1.0".into()),
        }
    }

    #[rstest]
    fn saved_state_round_trips(dir: TempDir) {
        save_to(&file(&dir), &saved()).unwrap();
        assert_eq!(load_from(&file(&dir)).unwrap(), Some(saved()));
    }

    #[rstest]
    fn nothing_saved_is_none_not_an_error(dir: TempDir) {
        assert!(load_from(&file(&dir)).unwrap().is_none());
    }

    #[rstest]
    fn state_saved_by_the_first_release_still_loads(dir: TempDir) {
        fs::create_dir_all(file(&dir).parent().unwrap()).unwrap();
        fs::write(
            file(&dir),
            r#"{"version":1,"width":320,"height":470,"room":null}"#,
        )
        .unwrap();
        let saved = load_from(&file(&dir)).unwrap().unwrap();
        assert!(!saved.status_icon);
        assert!(saved.automatic_updates);
        assert_eq!(saved.failed_update, None);
    }

    #[rstest]
    #[case::not_json("{ width: 320")]
    #[case::missing_field(r#"{"version":1,"width":320}"#)]
    fn corrupt_file_is_a_parse_error(dir: TempDir, #[case] text: &str) {
        fs::create_dir_all(file(&dir).parent().unwrap()).unwrap();
        fs::write(file(&dir), text).unwrap();
        assert!(matches!(
            load_from(&file(&dir)),
            Err(LoadError::Parse { .. })
        ));
    }

    #[rstest]
    fn other_version_is_refused(dir: TempDir) {
        save_to(
            &file(&dir),
            &Saved {
                version: 2,
                ..saved()
            },
        )
        .unwrap();
        assert!(matches!(
            load_from(&file(&dir)),
            Err(LoadError::Version { found: 2, .. })
        ));
    }

    #[rstest]
    fn update_keeps_the_other_fields(dir: TempDir) {
        save_to(&file(&dir), &saved()).unwrap();
        update_at(&file(&dir), crate::shell::DEFAULT_SIZE, |s| {
            s.width = 300.;
            s.height = 480.;
        })
        .unwrap();
        update_at(&file(&dir), crate::shell::DEFAULT_SIZE, |s| {
            s.room = Some("RINCON_KITCHEN".into());
        })
        .unwrap();
        assert_eq!(
            load_from(&file(&dir)).unwrap(),
            Some(Saved {
                version: VERSION,
                width: 300.,
                height: 480.,
                room: Some("RINCON_KITCHEN".into()),
                status_icon: true,
                automatic_updates: false,
                failed_update: Some("1.1.0".into()),
            })
        );
    }

    #[rstest]
    fn update_starts_from_the_fallback_size(dir: TempDir) {
        update_at(&file(&dir), crate::shell::DEFAULT_SIZE, |s| {
            s.room = Some("RINCON_KITCHEN".into());
        })
        .unwrap();
        let saved = load_from(&file(&dir)).unwrap().unwrap();
        assert_eq!(saved.size(), crate::shell::DEFAULT_SIZE);
    }
}
