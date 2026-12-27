//! The copy of Sone that is running, and how to put another in its place.
//!
//! What differs is one `platform` file per system, which offers:
//!
//! - `asset()`: the download that updates Sone on this system.
//! - `root(exe)`: what that download replaces, `None` when `exe` is not laid out like one.
//! - `beside(root)`: a folder on the same disk as `root`, where a rename can reach it.
//! - `unpack(download, dir)`: writes a new `root` into the empty `dir`.
//! - `replace(root, dir)`: puts what `unpack` wrote where Sone is.
//! - `sweep(root)`: deletes what only the program that was replaced kept `replace` from deleting.

#[cfg_attr(target_os = "macos", path = "macos.rs")]
#[cfg_attr(target_os = "linux", path = "linux.rs")]
#[cfg_attr(windows, path = "windows.rs")]
mod platform;

use std::{
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
};

use semver::Version;
use tempfile::TempDir;

pub use platform::asset;
#[cfg(target_os = "macos")]
pub use platform::reopen_after_exit;

const DIR_PREFIX: &str = ".sone-update-";

/// Whether [`Staged::install`] is safe long before Sone quits.
///
/// macOS checks a running app's permissions, such as the one for the local network, against the
/// signature of whatever is on disk at its path. There the update has to wait.
pub const INSTALLS_WHILE_RUNNING: bool = !cfg!(target_os = "macos");

/// Errors from reading or replacing the files of this copy of Sone.
#[derive(Debug, thiserror::Error)]
pub enum InstallError {
    #[error("{} is not laid out like a Sone download", .0.display())]
    Layout(PathBuf),
    #[error("failed to {action} {}: {source}", path.display())]
    Io {
        action: &'static str,
        path: PathBuf,
        source: io::Error,
    },
    #[error("{program} refused the update: {message}")]
    Refused {
        program: &'static str,
        message: String,
    },
}

impl InstallError {
    fn io(action: &'static str, path: &Path) -> impl FnOnce(io::Error) -> Self {
        move |source| Self::Io {
            action,
            path: path.to_owned(),
            source,
        }
    }
}

/// The files of a copy of Sone that a download can replace.
#[derive(Debug)]
pub struct Installation {
    root: PathBuf,
}

impl Installation {
    pub fn of(exe: &Path) -> Result<Self, InstallError> {
        platform::root(exe)
            .map(|root| Self {
                root: root.to_owned(),
            })
            .ok_or_else(|| InstallError::Layout(exe.to_owned()))
    }

    /// Makes a folder for the update, which also proves that this user may write there.
    pub fn make_room(self) -> Result<Room, InstallError> {
        let beside = platform::beside(&self.root);
        let dir = tempfile::Builder::new()
            .prefix(DIR_PREFIX)
            .tempdir_in(beside)
            .map_err(InstallError::io("write in", beside))?;
        Ok(Room {
            root: self.root,
            dir,
        })
    }
}

/// An empty folder beside Sone.
#[derive(Debug)]
pub struct Room {
    root: PathBuf,
    dir: TempDir,
}

impl Room {
    pub fn unpack(self, version: Version, download: &[u8]) -> Result<Staged, InstallError> {
        platform::unpack(download, self.dir.path())?;
        Ok(Staged {
            version,
            root: self.root,
            dir: self.dir,
        })
    }
}

/// A newer Sone on disk beside this one. Dropping it deletes it.
#[derive(Debug)]
pub struct Staged {
    version: Version,
    root: PathBuf,
    dir: TempDir,
}

impl Staged {
    #[must_use]
    pub const fn version(&self) -> &Version {
        &self.version
    }

    /// Puts the update where Sone is, for the next launch, and returns that place.
    pub fn install(self) -> Result<PathBuf, InstallError> {
        platform::replace(&self.root, self.dir.path())?;
        if let Err(err) = self.dir.close() {
            log::warn!("could not delete the Sone that was replaced: {err}");
        }
        Ok(self.root)
    }
}

/// Deletes what an earlier run could not, such as the update of a Sone that was killed.
///
/// Call it before the first check. A second Sone that is unpacking an update at that moment loses
/// it, and tries again later.
pub fn sweep(exe: &Path) {
    let Some(root) = platform::root(exe) else {
        return;
    };
    platform::sweep(root);
    let Ok(entries) = fs::read_dir(platform::beside(root)) else {
        return;
    };
    let is_ours = |name: &OsStr| {
        name.to_str()
            .is_some_and(|name| name.starts_with(DIR_PREFIX))
    };
    for entry in entries
        .flatten()
        .filter(|entry| is_ours(&entry.file_name()))
    {
        if let Err(err) = fs::remove_dir_all(entry.path()) {
            log::warn!("could not delete {}: {err}", entry.path().display());
        }
    }
}

#[cfg(unix)]
fn run(program: &'static str, command: &mut std::process::Command) -> Result<(), InstallError> {
    let refused = |message| InstallError::Refused { program, message };
    let output = command.output().map_err(|err| refused(err.to_string()))?;
    if output.status.success() {
        return Ok(());
    }
    let message = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    Err(refused(message))
}
