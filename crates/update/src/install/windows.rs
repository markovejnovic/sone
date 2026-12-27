use std::{
    fs, io,
    path::{Path, PathBuf},
};

use super::InstallError;

const PROGRAM: &str = "Sone.exe";

pub fn asset() -> String {
    "Sone-windows.exe".into()
}

/// The program itself, whatever the user has called it and wherever they keep it.
#[expect(
    clippy::unnecessary_wraps,
    reason = "the download for another system can be laid out wrong"
)]
pub const fn root(exe: &Path) -> Option<&Path> {
    Some(exe)
}

pub fn beside(exe: &Path) -> &Path {
    exe.parent().unwrap_or(exe)
}

pub fn unpack(download: &[u8], dir: &Path) -> Result<(), InstallError> {
    let program = dir.join(PROGRAM);
    fs::write(&program, download).map_err(InstallError::io("write", &program))
}

/// Windows lets a running program be renamed, though not deleted or written over.
pub fn replace(exe: &Path, dir: &Path) -> Result<(), InstallError> {
    let old = old(exe);
    delete(&old).map_err(InstallError::io("delete", &old))?;
    fs::rename(exe, &old).map_err(InstallError::io("rename", exe))?;
    let Err(source) = fs::rename(dir.join(PROGRAM), exe) else {
        return Ok(());
    };
    if let Err(err) = fs::rename(&old, exe) {
        log::error!("Sone is now {}: {err}", old.display());
    }
    Err(InstallError::io("replace", exe)(source))
}

pub fn sweep(exe: &Path) {
    let old = old(exe);
    if let Err(err) = delete(&old) {
        log::warn!("could not delete {}: {err}", old.display());
    }
}

/// `Sone.exe.old`.
fn old(exe: &Path) -> PathBuf {
    exe.with_added_extension("old")
}

fn delete(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(err) if err.kind() != io::ErrorKind::NotFound => Err(err),
        Ok(()) | Err(_) => Ok(()),
    }
}
