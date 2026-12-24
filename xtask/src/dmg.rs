use std::path::{Path, PathBuf};

use anyhow::Result;
use serde_json::json;
use xshell::{Shell, cmd};

use crate::{apple::developer_id, run};

const BACKGROUND: &str = "assets/macos/dmg.svg";
/// The background at one pixel per point.
const WIDTH: u16 = 640;
const HEIGHT: u16 = 400;
/// The background's fader runs between the middles of the two icons.
const APP_X: u16 = 160;
const APPLICATIONS_X: u16 = 480;
const ICON_Y: u16 = 168;

/// Packs `app` into a disk image whose window says to drag it into Applications.
pub fn pack(sh: &Shell, app: &Path) -> Result<PathBuf> {
    let dmg = app.with_file_name("Sone-macos.dmg");
    let staging = tempfile::tempdir()?;
    let background = staging.path().join("background.png");
    // dmgbuild finds the Retina picture by its name.
    let retina = staging.path().join("background@2x.png");
    let width = WIDTH.to_string();
    run(cmd!(
        sh,
        "sips --setProperty format png --resampleWidth {width} {BACKGROUND} --out {background}"
    ))?;
    run(cmd!(
        sh,
        "sips --setProperty format png {BACKGROUND} --out {retina}"
    ))?;

    let settings = staging.path().join("dmg.json");
    let spec = json!({
        "title": "Sone",
        "icon": app.join("Contents/Resources/Sone.icns"),
        "background": background,
        "icon-size": 128,
        "text-size": 13,
        "window": {
            "position": { "x": 200, "y": 200 },
            "size": { "width": WIDTH, "height": HEIGHT },
        },
        "format": "ULMO",
        "contents": [
            { "x": APP_X, "y": ICON_Y, "type": "file", "path": app },
            { "x": APPLICATIONS_X, "y": ICON_Y, "type": "link", "path": "/Applications" },
        ],
    });
    sh.write_file(&settings, spec.to_string())?;
    // create-dmg would have Finder open the window, which CI has no screen for.
    run(cmd!(
        sh,
        "pipx run --backend pip --spec dmgbuild --pip-args=--constraint=tools/dmgbuild.txt
        dmgbuild --settings {settings} Sone {dmg}"
    ))?;

    if let Some(identity) = developer_id() {
        cmd!(sh, "codesign --force --timestamp --sign {identity} {dmg}").run()?;
    }
    Ok(dmg)
}
