use std::{
    fs, io,
    os::unix::process::CommandExt as _,
    path::Path,
    process::{self, Command, Stdio},
};

use rustix::fs::{CWD, RenameFlags, renameat_with};

use super::{InstallError, run};

const APP: &str = "Sone.app";
const ARCHIVE: &str = "download.tar.gz";

pub fn asset() -> String {
    "Sone-macos-update.tar.gz".into()
}

/// The app, whatever the user has called it.
pub fn root(exe: &Path) -> Option<&Path> {
    let macos = exe.parent().filter(|dir| dir.ends_with("Contents/MacOS"))?;
    let app = macos.parent()?.parent()?;
    app.extension()
        .is_some_and(|extension| extension == "app")
        .then_some(app)
}

pub fn beside(app: &Path) -> &Path {
    app.parent().unwrap_or(app)
}

pub fn unpack(download: &[u8], dir: &Path) -> Result<(), InstallError> {
    let archive = dir.join(ARCHIVE);
    fs::write(&archive, download).map_err(InstallError::io("write", &archive))?;
    run(
        "tar",
        Command::new("/usr/bin/tar")
            .arg("-xzf")
            .arg(&archive)
            .arg("-C")
            .arg(dir),
    )?;
    fs::remove_file(&archive).map_err(InstallError::io("delete", &archive))?;
    // macOS calls an app whose files do not match its signature damaged, and will not open it.
    run(
        "codesign",
        Command::new("/usr/bin/codesign")
            .args(["--verify", "--deep", "--strict"])
            .arg(dir.join(APP)),
    )
}

/// Swaps the two apps in one step, so there is always one to open.
pub fn replace(app: &Path, dir: &Path) -> Result<(), InstallError> {
    renameat_with(CWD, dir.join(APP), CWD, app, RenameFlags::EXCHANGE)
        .map_err(|err| InstallError::io("replace", app)(err.into()))
}

pub const fn sweep(_app: &Path) {}

/// Opens `app` once this process has exited, behind whatever the user is doing.
pub fn reopen_after_exit(app: &Path) -> io::Result<()> {
    const SCRIPT: &str = r#"while kill -0 "$0" 2>/dev/null; do sleep 0.1; done; open -g "$1""#;
    Command::new("/bin/sh")
        .args(["-c", SCRIPT])
        .arg(process::id().to_string())
        .arg(app)
        .stdin(Stdio::null())
        .process_group(0)
        .spawn()
        .map(drop)
}
