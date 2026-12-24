use std::path::PathBuf;

use anyhow::{Context as _, Result, bail};
use xshell::{Shell, cmd};

#[derive(Debug)]
pub struct Built {
    pub binary: PathBuf,
    pub target_dir: PathBuf,
}

/// Builds Sone for release, for `triple` or else for this machine.
pub fn build(sh: &Shell, triple: Option<&str>) -> Result<Built> {
    let cargo = sh.var_os("CARGO").context("run with cargo xtask")?;
    let target = triple.map(|triple| format!("--target={triple}"));
    let messages = cmd!(
        sh,
        "{cargo} build --release --locked -p sone --bin sone
        --message-format=json-render-diagnostics {target...}"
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
