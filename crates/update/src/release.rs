use std::{sync::LazyLock, time::Duration};

use minisign_verify::{PublicKey, Signature};
use semver::Version;
use ureq::{Agent, tls::TlsConfig};

use crate::install;

const GITHUB: &str = "https://github.com/markovejnovic/sone/releases";
const KEY: &str = include_str!("../../../assets/update.pub");

const MAX_SIGNATURE_BYTES: u64 = 4 << 10;
/// Several times the largest download, which is under 10 MB.
const MAX_DOWNLOAD_BYTES: u64 = 64 << 20;

static AGENT: LazyLock<Agent> = LazyLock::new(|| {
    let config = Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_recv_body(Some(Duration::from_mins(10)))
        .user_agent("Sone")
        .tls_config(tls());
    config.build().new_agent()
});

/// The system's own, except on Linux, which has no one TLS library that is always there.
fn tls() -> TlsConfig {
    #[cfg(target_os = "linux")]
    return TlsConfig::default();
    #[cfg(not(target_os = "linux"))]
    TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build()
}

/// Where releases are published, and the key that signs them.
#[derive(Clone, Debug)]
pub struct Source {
    releases: String,
    asset: String,
    key: PublicKey,
}

/// A release that says it is newer. Only [`Source::download`] proves it.
#[derive(derive_more::Debug)]
pub struct Release {
    pub version: Version,
    #[debug(skip)]
    signature: Signature,
}

/// Errors returned by [`Source`].
#[derive(Debug, thiserror::Error)]
pub enum ReleaseError {
    #[error("failed to fetch {url}: {source}")]
    Fetch {
        url: String,
        #[source]
        source: Box<ureq::Error>,
    },
    #[error("{url} is not a minisign signature: {source}")]
    NotASignature {
        url: String,
        #[source]
        source: minisign_verify::Error,
    },
    #[error("the signature of {asset} is for {comment:?}")]
    OtherDownload { asset: String, comment: String },
    #[error("{asset} {version} does not match its signature: {source}")]
    Forged {
        asset: String,
        version: Version,
        #[source]
        source: minisign_verify::Error,
    },
}

impl Source {
    /// Sone's own releases for this computer.
    #[expect(
        clippy::expect_used,
        clippy::missing_panics_doc,
        reason = "the key is part of the build, and a test reads it"
    )]
    #[must_use]
    pub fn github() -> Self {
        let key = PublicKey::decode(KEY).expect("assets/update.pub is a minisign public key");
        Self::new(GITHUB, install::asset(), key)
    }

    #[must_use]
    pub fn new(releases: impl Into<String>, asset: impl Into<String>, key: PublicKey) -> Self {
        Self {
            releases: releases.into(),
            asset: asset.into(),
            key,
        }
    }

    pub(crate) fn newer_than(&self, current: &Version) -> Result<Option<Release>, ReleaseError> {
        let url = format!("{}/latest/download/{}.minisig", self.releases, self.asset);
        let text = String::from_utf8_lossy(&get(&url, MAX_SIGNATURE_BYTES)?).into_owned();
        let signature = Signature::decode(&text)
            .map_err(|source| ReleaseError::NotASignature { url, source })?;
        let version = self.version(signature.trusted_comment())?;
        Ok((version > *current).then_some(Release { version, signature }))
    }

    /// Reads `Sone-windows.exe 1.2.0`, so that no download can stand in for another.
    fn version(&self, comment: &str) -> Result<Version, ReleaseError> {
        comment
            .split_once(' ')
            .filter(|(asset, _)| *asset == self.asset)
            .and_then(|(_, version)| version.parse().ok())
            .ok_or_else(|| ReleaseError::OtherDownload {
                asset: self.asset.clone(),
                comment: comment.to_owned(),
            })
    }

    pub(crate) fn download(&self, release: &Release) -> Result<Vec<u8>, ReleaseError> {
        let Release { version, signature } = release;
        // By version, because the latest may have changed since the signature was read.
        let url = format!("{}/download/v{version}/{}", self.releases, self.asset);
        let bytes = get(&url, MAX_DOWNLOAD_BYTES)?;
        self.key
            .verify(&bytes, signature, false)
            .map_err(|source| ReleaseError::Forged {
                asset: self.asset.clone(),
                version: version.clone(),
                source,
            })?;
        Ok(bytes)
    }
}

fn get(url: &str, limit: u64) -> Result<Vec<u8>, ReleaseError> {
    AGENT
        .get(url)
        .call()
        .and_then(|mut answer| answer.body_mut().with_config().limit(limit).read_to_vec())
        .map_err(|source| ReleaseError::Fetch {
            url: url.to_owned(),
            source: Box::new(source),
        })
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[rstest]
    fn this_build_has_a_key_and_a_download() {
        let source = Source::github();
        assert!(source.asset.starts_with("Sone-"), "{}", source.asset);
    }
}
