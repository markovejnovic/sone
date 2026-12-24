use std::{
    env, fs,
    path::{Path, PathBuf},
};

use anyhow::{Context as _, Result, bail};
use plist::{Dictionary, Value};
use xshell::{Shell, cmd};

use crate::run;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Mac,
    Simulator,
    Device,
    AppStore,
}

pub fn bundle(sh: &Shell, target: Target) -> Result<PathBuf> {
    let (sdk, triple, subdir) = match target {
        Target::Mac => ("macosx", None, ""),
        Target::Simulator => ("iphonesimulator", Some("aarch64-apple-ios-sim"), "ios"),
        Target::Device => ("iphoneos", Some("aarch64-apple-ios"), "ios-device"),
        Target::AppStore => ("iphoneos", Some("aarch64-apple-ios"), "ios-appstore"),
    };
    if let Some(xcode) = env::var_os("XCODE") {
        sh.set_var(
            "DEVELOPER_DIR",
            Path::new(&xcode).join("Contents/Developer"),
        );
    } else if env::var_os("DEVELOPER_DIR").is_none() {
        sh.set_var(
            "DEVELOPER_DIR",
            "/Applications/Xcode.app/Contents/Developer",
        );
    }

    let signing = match target {
        Target::Mac => Signing::Mac,
        Target::Simulator => Signing::Simulator,
        Target::Device | Target::AppStore => Signing::from_profile(sh)?,
    };
    let mac = target == Target::Mac;
    let (source, device, minimum_key) = if mac {
        ("assets/macos/Info.plist", "mac", "LSMinimumSystemVersion")
    } else {
        ("assets/ios/Info.plist", "iphone", "MinimumOSVersion")
    };
    let mut info = dictionary(source)?;
    let minimum = info
        .get(minimum_key)
        .and_then(Value::as_string)
        .context(minimum_key)?;
    if !mac {
        sh.set_var("IPHONEOS_DEPLOYMENT_TARGET", minimum);
    }
    let binary = build(sh, triple)?;
    let root = binary
        .ancestors()
        .nth(if mac { 2 } else { 3 })
        .context("Cargo target directory")?;
    let out = sh.create_dir(root.join(subdir))?;
    let staging = tempfile::tempdir_in(&out)?;
    let app = staging.path().join("Payload/Sone.app");
    let (contents, resources) = if mac {
        let contents = app.join("Contents");
        let bin = sh.create_dir(contents.join("MacOS"))?;
        fs::copy(binary, bin.join("Sone"))?;
        let resources = sh.create_dir(contents.join("Resources"))?;
        (contents, resources)
    } else {
        sh.create_dir(&app)?;
        fs::copy(binary, app.join("Sone"))?;
        fs::copy(
            "assets/PrivacyInfo.xcprivacy",
            app.join("PrivacyInfo.xcprivacy"),
        )?;
        (app.clone(), app.clone())
    };

    let icons = staging.path().join("icons.plist");
    run(cmd!(
        sh,
        "xcrun actool assets/Sone.icon --compile {resources}
        --app-icon Sone --include-all-app-icons --output-partial-info-plist {icons}
        --platform {sdk} --target-device {device} --minimum-deployment-target {minimum}
        --enable-on-demand-resources NO --errors --warnings --output-format human-readable-text"
    ))?;
    info.extend(dictionary(icons)?);
    let version = env!("CARGO_PKG_VERSION");
    let number = env::var("SONE_BUILD")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| version.into());
    info.insert("CFBundleShortVersionString".into(), version.into());
    info.insert("CFBundleVersion".into(), number.into());
    if !mac {
        ios_metadata(sh, &mut info, sdk)?;
    }
    let plist = contents.join("Info.plist");
    Value::Dictionary(info).to_file_xml(&plist)?;
    cmd!(sh, "plutil -lint -s {plist}").run()?;

    signing.sign(sh, &app, staging.path())?;

    if target == Target::AppStore {
        let _dir = sh.push_dir(staging.path());
        cmd!(sh, "zip -qry Sone.ipa Payload").run()?;
        fs::rename(staging.path().join("Sone.ipa"), out.join("Sone.ipa"))?;
    }
    let dest = out.join("Sone.app");
    sh.remove_path(&dest)?;
    fs::rename(app, &dest)?;
    Ok(if target == Target::AppStore {
        out.join("Sone.ipa")
    } else {
        dest
    })
}

fn build(sh: &Shell, triple: Option<&str>) -> Result<PathBuf> {
    let cargo = sh.var_os("CARGO").context("run with cargo xtask")?;
    let target = triple.map(|arch| format!("--target={arch}"));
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
            return Ok(path.into());
        }
    }
    bail!("Cargo did not produce a Sone executable")
}

fn dictionary(path: impl AsRef<Path>) -> Result<Dictionary> {
    Value::from_file(path)?
        .into_dictionary()
        .context("expected a plist dictionary")
}

fn ios_metadata(sh: &Shell, info: &mut Dictionary, sdk: &str) -> Result<()> {
    let platform = if sdk == "iphoneos" {
        "iPhoneOS"
    } else {
        "iPhoneSimulator"
    };
    let xcode = cmd!(sh, "xcodebuild -version").read()?;
    let (version, build) = xcode
        .strip_prefix("Xcode ")
        .and_then(|s| s.split_once("\nBuild version "))
        .context("unexpected xcodebuild version")?;
    let mut parts = version.split('.');
    let xcode_version = format!(
        "{}{}{}",
        parts.next().unwrap_or_default(),
        parts.next().unwrap_or("0"),
        parts.next().unwrap_or("0")
    );
    let sdk_version = cmd!(sh, "xcrun --sdk {sdk} --show-sdk-version").read()?;
    let sdk_build = cmd!(sh, "xcrun --sdk {sdk} --show-sdk-build-version").read()?;
    info.insert(
        "CFBundleSupportedPlatforms".into(),
        vec![platform.into()].into(),
    );
    info.insert(
        "BuildMachineOSBuild".into(),
        cmd!(sh, "sw_vers -buildVersion").read()?.into(),
    );
    info.insert("DTXcode".into(), xcode_version.into());
    info.insert("DTXcodeBuild".into(), build.into());
    info.insert("DTPlatformName".into(), sdk.into());
    info.insert("DTPlatformBuild".into(), sdk_build.as_str().into());
    info.insert("DTSDKBuild".into(), sdk_build.into());
    info.insert("DTSDKName".into(), format!("{sdk}{sdk_version}").into());
    info.insert("DTPlatformVersion".into(), sdk_version.into());
    Ok(())
}

enum Signing {
    Mac,
    Simulator,
    Provisioned {
        profile: PathBuf,
        identity: String,
        entitlements: Value,
    },
}

impl Signing {
    fn from_profile(sh: &Shell) -> Result<Self> {
        let profile = PathBuf::from(
            sh.var_os("SONE_PROFILE")
                .filter(|v| !v.is_empty())
                .context("set SONE_PROFILE to a .mobileprovision file")?,
        );
        let xml = cmd!(sh, "security cms -D -i {profile}").read()?;
        let mut data = Value::from_reader_xml(xml.as_bytes())?
            .into_dictionary()
            .context("invalid provisioning profile")?;
        let entitlements = data
            .remove("Entitlements")
            .context("missing profile entitlements")?;
        let certs = data
            .get("DeveloperCertificates")
            .and_then(Value::as_array)
            .context("missing profile certificates")?;
        let identities = cmd!(sh, "security find-identity -v -p codesigning").read()?;
        for cert in certs {
            let der = cert.as_data().context("invalid developer certificate")?;
            let digest = cmd!(sh, "shasum -a 1").stdin(der).read()?;
            let identity = digest
                .split_whitespace()
                .next()
                .context("missing certificate fingerprint")?
                .to_ascii_uppercase();
            if identities.split_whitespace().any(|word| word == identity) {
                return Ok(Self::Provisioned {
                    profile,
                    identity,
                    entitlements,
                });
            }
        }
        bail!("no keychain identity matches {}", profile.display())
    }

    fn sign(self, sh: &Shell, app: &Path, staging: &Path) -> Result<()> {
        match self {
            Self::Mac => {
                let identity = env::var("SONE_SIGN_IDENTITY")
                    .ok()
                    .filter(|v| !v.is_empty())
                    .unwrap_or_else(|| "-".into());
                let timestamp = (identity != "-").then_some("--timestamp");
                cmd!(
                    sh,
                    "codesign --force --options runtime {timestamp...} --sign {identity} {app}"
                )
                .run()?;
            }
            Self::Simulator => cmd!(sh, "codesign --force --sign - {app}").run()?,
            Self::Provisioned {
                profile,
                identity,
                entitlements,
            } => {
                fs::copy(profile, app.join("embedded.mobileprovision"))?;
                let path = staging.join("entitlements.plist");
                entitlements.to_file_xml(&path)?;
                cmd!(
                    sh,
                    "codesign --force --sign {identity} --entitlements {path} {app}"
                )
                .run()?;
            }
        }
        cmd!(sh, "codesign --verify --strict --verbose=1 {app}").run()?;
        Ok(())
    }
}
