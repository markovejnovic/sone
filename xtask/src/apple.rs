use std::{
    env, fs,
    path::{Path, PathBuf},
};

use anyhow::{Context as _, Result, bail, ensure};
use plist::{Dictionary, Value};
use xshell::{Shell, cmd};

use crate::{
    cargo::{Built, Updates, build},
    run,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Mac,
    MacSandbox,
    MacAppStore,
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
            Self::Mac | Self::MacSandbox | Self::MacAppStore => Platform::MacOs,
            Self::Simulator => Platform::IPhoneSimulator,
            Self::Device | Self::AppStore => Platform::IPhoneOs,
        }
    }

    /// Where the bundle goes, below the Cargo target directory.
    const fn out_dir(self) -> &'static str {
        match self {
            Self::Mac => "",
            Self::MacSandbox => "mac-sandbox",
            Self::MacAppStore => "mac-appstore",
            Self::Simulator => "ios",
            Self::Device => "ios-device",
            Self::AppStore => "ios-appstore",
        }
    }

    /// Apple forbids an app from its stores to update itself in any other way.
    fn updates(self) -> Updates {
        match self {
            Self::Mac => Updates::of_download(),
            Self::MacSandbox
            | Self::MacAppStore
            | Self::Simulator
            | Self::Device
            | Self::AppStore => Updates::Elsewhere,
        }
    }

    fn signing(self, sh: &Shell) -> Result<Signing> {
        match self {
            Self::Mac => Ok(Signing::Mac),
            Self::MacSandbox => Ok(Signing::Sandbox),
            Self::Simulator => Ok(Signing::Simulator),
            Self::MacAppStore | Self::Device | Self::AppStore => {
                Signing::from_profile(sh, self.platform())
            }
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
    let Built { binary, target_dir } = build(sh, platform.triple(), target.updates())?;
    let out = sh.create_dir(target_dir.join(target.out_dir()))?;
    let staging = tempfile::tempdir_in(&out)?;
    let app = staging.path().join("Payload/Sone.app");
    let Layout {
        contents,
        resources,
    } = lay_out(sh, platform, &app, &binary)?;
    sh.copy_file(crate::NOTICES, &resources)?;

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
    if target != Target::Mac {
        platform_metadata(sh, &mut info, platform)?;
    }
    let plist = contents.join("Info.plist");
    Value::Dictionary(info).to_file_xml(&plist)?;
    cmd!(sh, "plutil -lint -s {plist}").run()?;

    signing.sign(sh, &app, staging.path())?;

    let package = match target {
        Target::AppStore => Some(archive(sh, staging.path(), &out)?),
        Target::MacAppStore => Some(installer(sh, &app, staging.path(), &out)?),
        Target::Mac | Target::MacSandbox | Target::Simulator | Target::Device => None,
    };
    let dest = out.join("Sone.app");
    sh.remove_path(&dest)?;
    fs::rename(app, &dest)?;
    Ok(package.unwrap_or(dest))
}

fn installer(sh: &Shell, app: &Path, staging: &Path, out: &Path) -> Result<PathBuf> {
    let identity = env::var("SONE_MAC_INSTALLER_IDENTITY")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "3rd Party Mac Developer Installer".into());
    let pkg = staging.join("Sone.pkg");
    run(cmd!(
        sh,
        "productbuild --component {app} /Applications --sign {identity} {pkg}"
    ))?;
    run(cmd!(sh, "pkgutil --check-signature {pkg}"))?;
    let dest = out.join("Sone.pkg");
    fs::rename(pkg, &dest)?;
    Ok(dest)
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
        sh.copy_file("assets/PrivacyInfo.xcprivacy", &resources)?;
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

fn dictionary(path: impl AsRef<Path>) -> Result<Dictionary> {
    Value::from_file(path)?
        .into_dictionary()
        .context("expected a plist dictionary")
}

fn platform_metadata(sh: &Shell, info: &mut Dictionary, platform: Platform) -> Result<()> {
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

/// The identity to sign Mac downloads with, if any; without one, Sone is signed ad hoc.
pub fn developer_id() -> Option<String> {
    env::var("SONE_SIGN_IDENTITY")
        .ok()
        .filter(|v| !v.is_empty() && v != "-")
}

#[derive(Debug)]
enum Signing {
    Mac,
    Sandbox,
    Simulator,
    Provisioned {
        platform: Platform,
        profile: PathBuf,
        identity: String,
        entitlements: Value,
    },
}

impl Signing {
    fn from_profile(sh: &Shell, platform: Platform) -> Result<Self> {
        let key = if platform == Platform::MacOs {
            "SONE_MAC_PROFILE"
        } else {
            "SONE_PROFILE"
        };
        let profile = PathBuf::from(
            sh.var_os(key)
                .filter(|v| !v.is_empty())
                .with_context(|| format!("set {key} to a provisioning profile"))?,
        );
        let xml = cmd!(sh, "security cms -D -i {profile}").read()?;
        let mut data = Value::from_reader_xml(xml.as_bytes())?
            .into_dictionary()
            .context("invalid provisioning profile")?;
        let mut entitlements = data
            .remove("Entitlements")
            .context("missing profile entitlements")?;
        if platform == Platform::MacOs {
            ensure!(
                data.get("Platform")
                    .and_then(Value::as_array)
                    .is_some_and(|p| p.iter().any(|x| x.as_string() == Some("OSX")))
                    && !data.contains_key("ProvisionedDevices")
                    && !data.contains_key("ProvisionsAllDevices"),
                "expected a Mac App Store distribution profile"
            );
            let info = dictionary(platform.info_plist())?;
            let bundle = info
                .get("CFBundleIdentifier")
                .and_then(Value::as_string)
                .context("missing bundle ID")?;
            entitlements = mac_entitlements(&entitlements, bundle)?;
        }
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
                    platform,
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
                let developer_id = developer_id();
                let timestamp = developer_id.is_some().then_some("--timestamp");
                let identity = developer_id.as_deref().unwrap_or("-");
                cmd!(
                    sh,
                    "codesign --force --options runtime {timestamp...} --sign {identity} {app}"
                )
                .run()?;
            }
            Self::Sandbox => {
                cmd!(
                    sh,
                    "codesign --force --options runtime --sign -
                    --entitlements assets/macos/Sone.entitlements {app}"
                )
                .run()?;
            }
            Self::Simulator => cmd!(sh, "codesign --force --sign - {app}").run()?,
            Self::Provisioned {
                platform,
                profile,
                identity,
                entitlements,
            } => {
                let mac = platform == Platform::MacOs;
                if mac {
                    embed_mac_profile(&profile, app)?;
                } else {
                    fs::copy(profile, app.join("embedded.mobileprovision"))?;
                }
                let options = mac
                    .then_some(["--options", "runtime"])
                    .into_iter()
                    .flatten();
                let path = staging.join("entitlements.plist");
                entitlements.to_file_xml(&path)?;
                cmd!(
                    sh,
                    "codesign --force {options...} --sign {identity} --entitlements {path} {app}"
                )
                .run()?;
            }
        }
        cmd!(sh, "codesign --verify --strict --verbose=1 {app}").run()?;
        Ok(())
    }
}

// productbuild installs files as root. An embedded profile copied from a
// private file must still be readable by the user launching the app.
fn embed_mac_profile(profile: &Path, app: &Path) -> Result<()> {
    let dest = app.join("Contents/embedded.provisionprofile");
    fs::copy(profile, &dest)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(dest, fs::Permissions::from_mode(0o644))?;
    }
    Ok(())
}

// A profile lists allowed capabilities. Only claim the IDs needed by TestFlight
// and the sandbox permissions used for local speaker discovery and control.
fn mac_entitlements(allowed: &Value, bundle: &str) -> Result<Value> {
    const APP_ID: &str = "com.apple.application-identifier";
    const TEAM: &str = "com.apple.developer.team-identifier";
    let ids = allowed
        .as_dictionary()
        .context("expected profile entitlements")?;
    let team = ids
        .get(TEAM)
        .and_then(Value::as_string)
        .context("missing team ID")?;
    let app_id = ids
        .get(APP_ID)
        .and_then(Value::as_string)
        .context("missing Mac app ID")?;
    ensure!(
        app_id == format!("{team}.{bundle}"),
        "profile does not match {bundle}"
    );
    let mut sandbox = dictionary("assets/macos/Sone.entitlements")?;
    sandbox.insert(APP_ID.into(), app_id.into());
    sandbox.insert(TEAM.into(), team.into());
    Ok(sandbox.into())
}

#[cfg(all(test, unix))]
mod tests {
    use std::{fs, os::unix::fs::PermissionsExt as _};

    #[test]
    fn mac_profile_is_readable_only_in_the_installed_copy() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let source = dir.path().join("private.provisionprofile");
        fs::write(&source, b"profile")?;
        fs::set_permissions(&source, fs::Permissions::from_mode(0o600))?;
        let app = dir.path().join("Sone.app");
        fs::create_dir_all(app.join("Contents"))?;
        super::embed_mac_profile(&source, &app)?;
        let embedded = app.join("Contents/embedded.provisionprofile");
        assert_eq!(fs::read(&embedded)?, b"profile");
        assert_eq!(fs::metadata(embedded)?.permissions().mode() & 0o777, 0o644);
        assert_eq!(fs::metadata(source)?.permissions().mode() & 0o777, 0o600);
        Ok(())
    }
}
