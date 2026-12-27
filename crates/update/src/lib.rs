//! Replaces a Sone that came from GitHub with a newer release.
//!
//! Every download has a `.minisig` beside it, whose signed comment names the download and its
//! version. That one small file says whether there is anything newer. The download itself is only
//! written to disk once its signature has been checked against the key in this build.
//!
//! Stores update Sone themselves, and Apple's forbids any other way, so their builds leave this
//! crate out.

mod install;
mod release;

use std::path::Path;

use semver::Version;

#[cfg(target_os = "macos")]
pub use install::reopen_after_exit;
pub use install::{INSTALLS_WHILE_RUNNING, InstallError, Staged, sweep};
pub use release::{ReleaseError, Source};

use crate::install::Installation;

/// What [`check`] found.
#[derive(Debug)]
pub enum Found {
    Nothing,
    /// A newer release, on disk and ready to install.
    Staged(Staged),
    /// A newer release that cannot be written over this copy of Sone.
    ByHand {
        version: Version,
        reason: InstallError,
    },
}

/// Errors returned by [`check`].
#[derive(Debug, thiserror::Error)]
pub enum CheckError {
    #[error(transparent)]
    Release(#[from] ReleaseError),
    #[error(transparent)]
    Install(#[from] InstallError),
}

/// Gets the latest release ready to replace the Sone at `exe`, if it is newer than `current`.
///
/// Blocks for as long as the download takes.
pub fn check(source: &Source, exe: &Path, current: &Version) -> Result<Found, CheckError> {
    let Some(release) = source.newer_than(current)? else {
        return Ok(Found::Nothing);
    };
    // Before the download, so that a copy nobody can replace does not fetch one every day.
    let room = match Installation::of(exe).and_then(Installation::make_room) {
        Ok(room) => room,
        Err(reason) => {
            return Ok(Found::ByHand {
                version: release.version,
                reason,
            });
        }
    };
    let download = source.download(&release)?;
    Ok(Found::Staged(room.unpack(release.version, &download)?))
}
