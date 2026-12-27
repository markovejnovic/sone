use std::{
    ffi::{OsStr, OsString},
    net::{SocketAddrV4, ToSocketAddrs as _},
    time::{Duration, Instant},
};

use anyhow::{Context as _, bail};
use sone_kit::{fixtures::Fixture, shell, shot::ShotPolicy, vm::Vm};
use sone_sonos::{UPNP_PORT, Writes};
use strum::VariantNames as _;

#[derive(Debug)]
pub struct Launch {
    pub mode: Mode,
    pub timing: Timing,
    pub window: shell::Options,
    /// Whether to look for newer releases, unless the user has turned that off in Settings.
    #[cfg(feature = "updater")]
    pub updates: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Timing {
    pub started: Instant,
    pub trace: bool,
    pub quit_after: Option<Duration>,
}

#[derive(Debug)]
pub enum Mode {
    Fixture {
        name: String,
        vm: Box<Vm>,
    },
    Live {
        writes: Writes,
        seeds: Vec<SocketAddrV4>,
    },
}

impl Launch {
    pub fn from_env(started: Instant) -> anyhow::Result<Self> {
        Self::from_vars(started, |name| {
            #[cfg(all(target_os = "android", feature = "demo"))]
            if name == "SONE_STATE" {
                return Some("main".into());
            }
            std::env::var_os(name)
        })
    }

    fn from_vars(
        started: Instant,
        lookup: impl Fn(&str) -> Option<OsString>,
    ) -> anyhow::Result<Self> {
        let var = |name| {
            lookup(name)
                .and_then(|value| value.into_string().ok())
                .filter(|value| !value.is_empty())
        };
        let mode = match var("SONE_STATE") {
            Some(name) => {
                let Some(vm) = fixture(&name) else {
                    bail!(
                        "SONE_STATE={name:?} is not a fixture (one of {})",
                        fixture_names().join(", ")
                    );
                };
                Mode::Fixture {
                    name,
                    vm: Box::new(vm),
                }
            }
            None => Mode::Live {
                writes: writes(lookup("SONE_READ_ONLY").as_deref()),
                seeds: var("SONE_SEED")
                    .as_deref()
                    .map(seeds)
                    .transpose()?
                    .unwrap_or_default(),
            },
        };
        let policy = match mode {
            Mode::Fixture { .. } => ShotPolicy::FIXTURE,
            Mode::Live { .. } => ShotPolicy::LIVE,
        };
        let window = shell::Options::from_vars(policy, &lookup)?;
        let window = shell::Options {
            remember: window.remember && matches!(mode, Mode::Live { .. }),
            ..window
        };
        let quit_after = var("SONE_QUIT_AFTER_MS")
            .map(|raw| {
                raw.trim()
                    .parse::<u64>()
                    .map(Duration::from_millis)
                    .with_context(|| format!("SONE_QUIT_AFTER_MS={raw:?} is not milliseconds"))
            })
            .transpose()?;
        Ok(Self {
            #[cfg(feature = "updater")]
            updates: matches!(mode, Mode::Live { .. }) && lookup("SONE_NO_UPDATE").is_none(),
            mode,
            timing: Timing {
                started,
                trace: window.trace,
                quit_after,
            },
            window,
        })
    }
}

fn fixture(name: &str) -> Option<Vm> {
    let fixture = name.parse().ok().map(Fixture::vm);
    #[cfg(feature = "shot")]
    let fixture = fixture.or_else(|| name.parse().ok().map(crate::scenes::Scene::vm));
    fixture
}

fn fixture_names() -> Vec<&'static str> {
    let names = Fixture::VARIANTS.iter();
    #[cfg(feature = "shot")]
    let names = names.chain(crate::scenes::Scene::VARIANTS);
    names.copied().collect()
}

const fn writes(read_only: Option<&OsStr>) -> Writes {
    match read_only {
        None => Writes::Live,
        Some(_) => Writes::DryRun,
    }
}

fn seeds(raw: &str) -> anyhow::Result<Vec<SocketAddrV4>> {
    raw.split(',')
        .map(str::trim)
        .filter(|seed| !seed.is_empty())
        .map(|seed| {
            let with_port = if seed.contains(':') {
                seed.to_owned()
            } else {
                format!("{seed}:{UPNP_PORT}")
            };
            with_port
                .to_socket_addrs()
                .ok()
                .and_then(|mut addrs| {
                    addrs.find_map(|addr| match addr {
                        std::net::SocketAddr::V4(v4) => Some(v4),
                        std::net::SocketAddr::V6(_) => None,
                    })
                })
                .with_context(|| format!("SONE_SEED entry {seed:?} is not an IPv4 player address"))
        })
        .collect()
}

#[cfg(test)]
#[allow(
    clippy::panic,
    reason = "the lint only excuses test functions, not their helpers"
)]
mod tests {
    use super::*;
    use rstest::rstest;

    fn launch(vars: &[(&str, &str)]) -> Launch {
        Launch::from_vars(Instant::now(), |name| {
            vars.iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| OsString::from(value))
        })
        .unwrap()
    }

    #[rstest]
    #[case::unset(None, Writes::Live)]
    #[case::empty(Some(""), Writes::DryRun)]
    #[case::zero(Some("0"), Writes::DryRun)]
    #[case::one(Some("1"), Writes::DryRun)]
    #[case::anything(Some("yes"), Writes::DryRun)]
    fn read_only_whenever_set(#[case] raw: Option<&str>, #[case] expected: Writes) {
        let vars: Vec<(&str, &str)> = raw.map(|raw| ("SONE_READ_ONLY", raw)).into_iter().collect();
        let Mode::Live { writes, .. } = launch(&vars).mode else {
            panic!("no SONE_STATE starts the household");
        };
        assert_eq!(writes, expected);
    }

    #[rstest]
    #[case::live(&[], true)]
    #[case::fixture(&[("SONE_STATE", "main")], false)]
    #[cfg_attr(feature = "shot", case::shot(&[("SONE_SHOT", "/tmp/main.png")], false))]
    fn only_a_live_launch_remembers_the_size(
        #[case] vars: &[(&str, &str)],
        #[case] remember: bool,
    ) {
        assert_eq!(launch(vars).window.remember, remember);
    }

    #[cfg(feature = "updater")]
    #[rstest]
    #[case::live(&[], true)]
    #[case::fixture(&[("SONE_STATE", "main")], false)]
    #[case::told_not_to(&[("SONE_NO_UPDATE", "1")], false)]
    fn only_a_live_launch_updates(#[case] vars: &[(&str, &str)], #[case] updates: bool) {
        assert_eq!(launch(vars).updates, updates);
    }

    #[rstest]
    #[case::bare("198.51.100.21", &["198.51.100.21:1400"])]
    #[case::port("127.0.0.1:1401", &["127.0.0.1:1401"])]
    #[case::list("198.51.100.21, 198.51.100.22:1400,", &["198.51.100.21:1400", "198.51.100.22:1400"])]
    fn seeds_default_to_the_player_port(#[case] raw: &str, #[case] expected: &[&str]) {
        let expected: Vec<SocketAddrV4> = expected.iter().map(|s| s.parse().unwrap()).collect();
        assert_eq!(seeds(raw).unwrap(), expected);
    }

    #[rstest]
    fn seed_that_is_not_an_address_names_itself() {
        let err = seeds("living-room.invalid:x").unwrap_err();
        assert!(err.to_string().contains("living-room.invalid:x"), "{err}");
    }
}
