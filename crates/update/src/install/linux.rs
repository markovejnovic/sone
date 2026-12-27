use std::{env, fs, io, path::Path, process::Command};

use super::{InstallError, run};

const ARCHIVE: &str = "download.tar.gz";

pub fn asset() -> String {
    format!("Sone-linux-{}.tar.gz", env::consts::ARCH)
}

/// The folder that `bin` and `share` were unpacked into, such as `~/.local`.
pub fn root(exe: &Path) -> Option<&Path> {
    exe.ends_with("bin/sone").then(|| exe.parent()?.parent())?
}

pub const fn beside(prefix: &Path) -> &Path {
    prefix
}

pub fn unpack(download: &[u8], dir: &Path) -> Result<(), InstallError> {
    let archive = dir.join(ARCHIVE);
    fs::write(&archive, download).map_err(InstallError::io("write", &archive))?;
    run(
        "tar",
        Command::new("tar")
            .arg("-xzf")
            .arg(&archive)
            .arg("-C")
            .arg(dir),
    )?;
    fs::remove_file(&archive).map_err(InstallError::io("delete", &archive))
}

pub fn replace(prefix: &Path, dir: &Path) -> Result<(), InstallError> {
    // The program goes last: if anything before it fails, the old one still starts.
    for part in ["share", "bin"] {
        move_files(&dir.join(part), &prefix.join(part))
            .map_err(InstallError::io("replace the files in", &prefix.join(part)))?;
    }
    Ok(())
}

pub const fn sweep(_prefix: &Path) {}

/// Renames each file over the one it replaces, which a running program may still have open.
fn move_files(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let to = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            move_files(&entry.path(), &to)?;
        } else {
            fs::rename(entry.path(), to)?;
        }
    }
    Ok(())
}
