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

/// An SDK, and what the tools that take one want to know about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Platform {
    MacOs,
    IPhoneSimulator,
    IPhoneOs,
}

impl Target {
    const fn platform(self) -> Platform {
        match self {
            Self::Mac => Platform::MacOs,
            Self::Simulator => Platform::IPhoneSimulator,
            Self::Device | Self::AppStore => Platform::IPhoneOs,
        }
    }

    /// Where the bundle goes, below the Cargo target directory.
    const fn out_dir(self) -> &'static str {
        match self {
            Self::Mac => "",
            Self::Simulator => "ios",
            Self::Device => "ios-device",
            Self::AppStore => "ios-appstore",
        }
    }

    fn signing(self, sh: &Shell) -> Result<Signing> {
        match self {
            Self::Mac => Ok(Signing::Mac),
            Self::Simulator => Ok(Signing::Simulator),
            Self::Device | Self::AppStore => Signing::from_profile(sh),
        }
    }
}

impl Platform {
    const fn sdk(self) -> &'static str {
        match self {
            Self::MacOs => "macosx",
            Self::IPhoneSimulator => "iphonesimulator",
            Self::IPhoneOs => "iphoneos",
        }
    }

    /// The Rust target, unless it is the one Cargo builds for anyway.
    const fn triple(self) -> Option<&'static str> {
        match self {
            Self::MacOs => None,
            Self::IPhoneSimulator => Some("aarch64-apple-ios-sim"),
            Self::IPhoneOs => Some("aarch64-apple-ios"),
        }
    }

    const fn info_plist(self) -> &'static str {
        match self {
            Self::MacOs => "assets/macos/Info.plist",
            Self::IPhoneSimulator | Self::IPhoneOs => "assets/ios/Info.plist",
        }
    }

    const fn minimum_version_key(self) -> &'static str {
        match self {
            Self::MacOs => "LSMinimumSystemVersion",
            Self::IPhoneSimulator | Self::IPhoneOs => "MinimumOSVersion",
        }
    }

    const fn device(self) -> &'static str {
        match self {
            Self::MacOs => "mac",
            Self::IPhoneSimulator | Self::IPhoneOs => "iphone",
        }
    }

    /// The name `CFBundleSupportedPlatforms` lists it by.
    const fn bundle_name(self) -> &'static str {
        match self {
            Self::MacOs => "MacOSX",
            Self::IPhoneSimulator => "iPhoneSimulator",
            Self::IPhoneOs => "iPhoneOS",
        }
    }
}

/// Where the parts of an app go.
#[derive(Debug)]
struct Layout {
    contents: PathBuf,
    resources: PathBuf,
}

pub fn bundle(sh: &Shell, target: Target) -> Result<PathBuf> {
    let platform = target.platform();
    let sdk = platform.sdk();
    let device = platform.device();
    choose_xcode(sh);
    let signing = target.signing(sh)?;
    let mut info = dictionary(platform.info_plist())?;
    let minimum = info
        .get(platform.minimum_version_key())
        .and_then(Value::as_string)
        .context(platform.minimum_version_key())?;
    if platform != Platform::MacOs {
        sh.set_var("IPHONEOS_DEPLOYMENT_TARGET", minimum);
    }
    let Built { binary, target_dir } = build(sh, platform)?;
    let out = sh.create_dir(target_dir.join(target.out_dir()))?;
    let staging = tempfile::tempdir_in(&out)?;
    let app = staging.path().join("Payload/Sone.app");
    let Layout {
        contents,
        resources,
    } = lay_out(sh, platform, &app, &binary)?;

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
    let version = version.strip_suffix(".0").unwrap_or(version);
    let number = env::var("SONE_BUILD")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| version.into());
    info.insert("CFBundleShortVersionString".into(), version.into());
    info.insert("CFBundleVersion".into(), number.into());
    if platform != Platform::MacOs {
        ios_metadata(sh, &mut info, platform)?;
    }
    let plist = contents.join("Info.plist");
    Value::Dictionary(info).to_file_xml(&plist)?;
    cmd!(sh, "plutil -lint -s {plist}").run()?;

    signing.sign(sh, &app, staging.path())?;

    let ipa = match target {
        Target::AppStore => Some(archive(sh, staging.path(), &out)?),
        Target::Mac | Target::Simulator | Target::Device => None,
    };
    let dest = out.join("Sone.app");
    sh.remove_path(&dest)?;
    fs::rename(app, &dest)?;
    Ok(ipa.unwrap_or(dest))
}

fn choose_xcode(sh: &Shell) {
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
}

fn lay_out(sh: &Shell, platform: Platform, app: &Path, binary: &Path) -> Result<Layout> {
    if platform == Platform::MacOs {
        let contents = app.join("Contents");
        let bin = sh.create_dir(contents.join("MacOS"))?;
        fs::copy(binary, bin.join("Sone"))?;
        let resources = sh.create_dir(contents.join("Resources"))?;
        return Ok(Layout {
            contents,
            resources,
        });
    }
    sh.create_dir(app)?;
    fs::copy(binary, app.join("Sone"))?;
    fs::copy(
        "assets/PrivacyInfo.xcprivacy",
        app.join("PrivacyInfo.xcprivacy"),
    )?;
    Ok(Layout {
        contents: app.to_owned(),
        resources: app.to_owned(),
    })
}

fn archive(sh: &Shell, staging: &Path, out: &Path) -> Result<PathBuf> {
    let _dir = sh.push_dir(staging);
    cmd!(sh, "zip -qry Sone.ipa Payload").run()?;
    let ipa = out.join("Sone.ipa");
    fs::rename(staging.join("Sone.ipa"), &ipa)?;
    Ok(ipa)
}

#[derive(Debug)]
struct Built {
    binary: PathBuf,
    target_dir: PathBuf,
}

fn build(sh: &Shell, platform: Platform) -> Result<Built> {
    let cargo = sh.var_os("CARGO").context("run with cargo xtask")?;
    let target = platform.triple().map(|triple| format!("--target={triple}"));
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
            let depth = if platform.triple().is_some() { 3 } else { 2 };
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

fn dictionary(path: impl AsRef<Path>) -> Result<Dictionary> {
    Value::from_file(path)?
        .into_dictionary()
        .context("expected a plist dictionary")
}

fn ios_metadata(sh: &Shell, info: &mut Dictionary, platform: Platform) -> Result<()> {
    let sdk = platform.sdk();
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
        vec![platform.bundle_name().into()].into(),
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

#[derive(Debug)]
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
