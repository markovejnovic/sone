mod android;
mod apple;
mod cargo;
mod desktop;
mod dmg;

use std::{env, io, io::Write as _, path::Path, process::Command};

use android::Variant;
use anyhow::{Context as _, Result, bail, ensure};
use apple::Target;
use xshell::{Cmd, Shell};

const NOTICES: &str = "licenses/THIRD_PARTY_NOTICES.txt";

const USAGE: &str = "cargo mac [dmg|sandbox|appstore]
cargo linux
cargo windows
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
        ["mac", "dmg"] => dmg::pack(&sh, &apple::bundle(&sh, Target::Mac)?)?,
        ["mac", "sandbox"] => apple::bundle(&sh, Target::MacSandbox)?,
        ["mac", "appstore"] => apple::bundle(&sh, Target::MacAppStore)?,
        ["linux"] => desktop::linux(&sh)?,
        ["windows"] => desktop::windows(&sh)?,
        ["ios"] | ["ios", "simulator"] => apple::bundle(&sh, Target::Simulator)?,
        ["ios", "device"] => apple::bundle(&sh, Target::Device)?,
        ["ios", "appstore"] => apple::bundle(&sh, Target::AppStore)?,
        ["android"] | ["android", "debug"] => android::package(&sh, Variant::Debug)?,
        ["android", "demo"] => android::package(&sh, Variant::Demo)?,
        ["android", "release"] => android::package(&sh, Variant::Release)?,
        []
        | ["--help" | "-h"]
        | [
            "mac" | "linux" | "windows" | "ios" | "android",
            "--help" | "-h",
        ] => {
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
