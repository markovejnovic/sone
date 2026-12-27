use std::{env, path::PathBuf};

use anyhow::{Context as _, Result, bail};
use xshell::{Shell, cmd};

#[derive(Debug)]
pub struct Built {
    pub binary: PathBuf,
    pub target_dir: PathBuf,
}

/// Who replaces an installed Sone with a newer one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Updates {
    /// A store, or the person who built it.
    Elsewhere,
    /// Sone, from GitHub's releases.
    Itself,
}

impl Updates {
    /// What `SONE_SELF_UPDATE` asks for. CI sets it for the downloads. Without it, a build made at
    /// a desk stays what it is instead of turning into the latest release.
    pub fn of_download() -> Self {
        if env::var_os("SONE_SELF_UPDATE").is_some_and(|v| !v.is_empty()) {
            Self::Itself
        } else {
            Self::Elsewhere
        }
    }
}

/// Builds Sone for release, for `triple` or else for this machine.
pub fn build(sh: &Shell, triple: Option<&str>, updates: Updates) -> Result<Built> {
    let cargo = sh.var_os("CARGO").context("run with cargo xtask")?;
    let target = triple.map(|triple| format!("--target={triple}"));
    let features = (updates == Updates::Itself).then_some("--features=updater");
    let messages = cmd!(
        sh,
        "{cargo} build --release --locked -p sone --bin sone
        --message-format=json-render-diagnostics {target...} {features...}"
    )
    .read()?;
    for line in messages.lines().rev() {
        let msg: serde_json::Value = serde_json::from_str(line)?;
        if msg["reason"] == "compiler-artifact"
            && msg["target"]["name"] == "sone"
            && let Some(path) = msg["executable"].as_str()
        {
            let binary = PathBuf::from(path);
            // `<target>/release/sone`, with the triple before `release` when there is one.
            let depth = if triple.is_some() { 3 } else { 2 };
            let target_dir = binary
                .ancestors()
                .nth(depth)
                .context("Cargo target directory")?
                .to_owned();
            return Ok(Built { binary, target_dir });
        }
    }
    bail!("Cargo did not produce a Sone executable")
}
