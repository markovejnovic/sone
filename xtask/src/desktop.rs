use std::{env, path::PathBuf};

use anyhow::{Result, ensure};
use xshell::{Shell, cmd};

use crate::{
    cargo::{Built, Updates, build},
    run,
};

const APP_ID: &str = "com.markovejnovic.sone";

/// Packs `bin` and `share`, laid out to unpack straight into `~/.local` or `/usr/local`.
pub fn linux(sh: &Shell) -> Result<PathBuf> {
    ensure!(
        cfg!(target_os = "linux"),
        "run cargo linux on Linux: it links that system's libraries"
    );
    let Built { binary, target_dir } = build(sh, None, Updates::of_download())?;
    let staging = tempfile::tempdir_in(&target_dir)?;
    let root = staging.path();
    let bin = sh.create_dir(root.join("bin"))?;
    let applications = sh.create_dir(root.join("share/applications"))?;
    let icons = sh.create_dir(root.join("share/icons/hicolor/512x512/apps"))?;
    let docs = sh.create_dir(root.join("share/doc/sone"))?;
    sh.copy_file(binary, bin)?;
    sh.copy_file(crate::NOTICES, docs)?;
    sh.copy_file(format!("assets/linux/{APP_ID}.desktop"), applications)?;
    sh.copy_file(format!("assets/linux/{APP_ID}.png"), icons)?;
    let archive = target_dir.join(format!("Sone-linux-{}.tar.gz", env::consts::ARCH));
    run(cmd!(
        sh,
        "tar --create --gzip --file {archive} --owner=0 --group=0 --directory {root} bin share"
    ))?;
    Ok(archive)
}

pub fn windows(sh: &Shell) -> Result<PathBuf> {
    ensure!(
        cfg!(windows),
        "run cargo windows on Windows: gpui compiles its shaders with that SDK's fxc.exe"
    );
    let Built { binary, target_dir } = build(sh, None, Updates::of_download())?;
    let exe = target_dir.join("Sone-windows.exe");
    sh.copy_file(binary, &exe)?;
    Ok(exe)
}
