mod apple;

use std::{
    env, io,
    io::Write as _,
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Context as _, Result, bail, ensure};
use apple::Target;
use xshell::{Cmd, Shell, cmd};

const USAGE: &str = "cargo mac
cargo ios [simulator|device|appstore]
cargo android [debug|demo|release]";

fn main() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .context("workspace root")?;
    env::set_current_dir(root)?;
    let sh = Shell::new()?;
    let args = env::args().skip(1).collect::<Vec<_>>();
    let args = args.iter().map(String::as_str).collect::<Vec<_>>();
    let output = match args.as_slice() {
        ["mac"] => apple::bundle(&sh, Target::Mac)?,
        ["ios"] | ["ios", "simulator"] => apple::bundle(&sh, Target::Simulator)?,
        ["ios", "device"] => apple::bundle(&sh, Target::Device)?,
        ["ios", "appstore"] => apple::bundle(&sh, Target::AppStore)?,
        ["android"] | ["android", "debug"] => {
            android(&sh, "assembleDebug", "debug/Sone-debug.apk")?
        }
        ["android", "demo"] => android(&sh, "assembleDemo", "demo/Sone-demo.apk")?,
        ["android", "release"] => {
            android(&sh, "assembleRelease", "release/Sone-release-unsigned.apk")?
        }
        [] | ["--help" | "-h"] | ["mac" | "ios" | "android", "--help" | "-h"] => {
            writeln!(io::stdout(), "{USAGE}")?;
            return Ok(());
        }
        _ => bail!("expected one of\n{USAGE}"),
    };
    writeln!(io::stdout(), "{}", output.display())?;
    Ok(())
}

// Keep stdout usable as the path to the finished artifact.
fn run(cmd: Cmd<'_>) -> Result<()> {
    let mut command = Command::from(cmd);
    let status = command
        .stdout(io::stderr())
        .status()
        .with_context(|| format!("running {command:?}"))?;
    ensure!(status.success(), "{command:?} exited with {status}");
    Ok(())
}

fn android(sh: &Shell, task: &str, apk: &str) -> Result<PathBuf> {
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
    let gradle = env::var_os("GRADLE").unwrap_or_else(|| "gradle".into());
    run(cmd!(sh, "{gradle} --no-daemon {task}"))?;
    let apk = dir.join("build/outputs/apk").join(apk);
    ensure!(apk.is_file(), "missing {}", apk.display());
    Ok(apk)
}
