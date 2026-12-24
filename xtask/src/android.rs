use std::{
    env,
    path::{Path, PathBuf},
};

use anyhow::{Result, ensure};
use xshell::{Shell, cmd};

use crate::run;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    Debug,
    Demo,
    Release,
}

impl Variant {
    const fn gradle_task(self) -> &'static str {
        match self {
            Self::Debug => "assembleDebug",
            Self::Demo => "assembleDemo",
            Self::Release => "assembleRelease",
        }
    }

    /// Where Gradle leaves the package, below its `apk` outputs.
    const fn apk(self) -> &'static str {
        match self {
            Self::Debug => "debug/Sone-debug.apk",
            Self::Demo => "demo/Sone-demo.apk",
            Self::Release => "release/Sone-release-unsigned.apk",
        }
    }
}

pub fn package(sh: &Shell, variant: Variant) -> Result<PathBuf> {
    let dir = sh.current_dir().join("android");
    sh.change_dir(&dir);
    let mut path = vec![dir.join(".tools/bin")];
    if let Some(home) = env::var_os("HOME") {
        path.push(PathBuf::from(home).join(".cargo/bin"));
    }
    path.extend(env::split_paths(&env::var_os("PATH").unwrap_or_default()));
    sh.set_var("PATH", env::join_paths(path)?);
    let jdk = Path::new("/opt/homebrew/opt/openjdk@17/libexec/openjdk.jdk/Contents/Home");
    if env::var_os("JAVA_HOME").is_none() && jdk.is_dir() {
        sh.set_var("JAVA_HOME", jdk);
    }
    if env::var_os("ANDROID_HOME").is_none() && dir.join(".tools/sdk").is_dir() {
        sh.set_var("ANDROID_HOME", dir.join(".tools/sdk"));
    }
    if env::var_os("CARGO_TARGET_DIR").is_none() {
        sh.set_var("CARGO_TARGET_DIR", dir.join("build/cargo"));
    }
    if env::var_os("CARGO_PROFILE_DEV_DEBUG").is_none() {
        sh.set_var("CARGO_PROFILE_DEV_DEBUG", "0");
    }
    let task = variant.gradle_task();
    let gradle = env::var_os("GRADLE").unwrap_or_else(|| "gradle".into());
    run(cmd!(sh, "{gradle} --no-daemon {task}"))?;
    let apk = dir.join("build/outputs/apk").join(variant.apk());
    ensure!(apk.is_file(), "missing {}", apk.display());
    Ok(apk)
}
