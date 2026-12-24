use std::env;

/// Gives `Sone.exe` its icon, version and third-party notices.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    const RESOURCES: &str = "../../assets/windows/sone.rc";
    println!("cargo::rerun-if-changed=../../assets/windows");
    if env::var("CARGO_CFG_TARGET_OS")? != "windows" {
        return Ok(());
    }
    println!("cargo::rerun-if-changed=../../licenses/THIRD_PARTY_NOTICES.txt");
    let version = env::var("CARGO_PKG_VERSION")?.replace('.', ",");
    embed_resource::compile_for(RESOURCES, ["sone"], [format!("SONE_VERSION={version},0")])
        .manifest_optional()?;
    Ok(())
}
