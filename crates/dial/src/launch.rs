//! How this run was asked to start, read once from the environment (docs/architecture.md
//! section 9).
//!
//! `DIAL_STATE=<fixture>` draws a named view model with no network: a dial-kit fixture, or in a
//! `shot` build a `scenes` household through the presenter. Otherwise dial runs against
//! the household, writing nothing when `DIAL_READ_ONLY` is set (to anything, even empty) and
//! starting from `DIAL_SEED` players instead of mDNS. `DIAL_TRACE=1` logs launch timings;
//! `DIAL_QUIT_AFTER_MS` quits after that long, for launch measurements. The window's own
//! variables (`DIAL_SIZE`, `DIAL_SHOT`) are read here too, into the
//! [`shell::Options`] the window opens with; a fixture never remembers the window's size. Only
//! a shot's details (`DIAL_SHOT_DELAY_MS`, `DIAL_POINTER`) are left to `dial_kit::shot`.

use std::{
    ffi::{OsStr, OsString},
    net::{SocketAddrV4, ToSocketAddrs as _},
    time::{Duration, Instant},
};

use anyhow::{Context as _, bail};
use dial_kit::{fixtures, shell, vm::Vm};
use dial_sonos::Writes;

/// A player's UPnP port, when `DIAL_SEED` names only the address.
const PLAYER_PORT: u16 = 1400;

#[derive(Debug)]
pub struct Launch {
    pub mode: Mode,
    pub timing: Timing,
    pub window: shell::Options,
}

/// The launch measurements this run takes.
#[derive(Clone, Copy, Debug)]
pub struct Timing {
    /// When the process started, for the `DIAL_TRACE` timings.
    pub started: Instant,
    /// `DIAL_TRACE=1`: log the first frame and the household's first `Ready`.
    pub trace: bool,
    pub quit_after: Option<Duration>,
}

#[derive(Debug)]
pub enum Mode {
    /// A fixture by name; no household, no network.
    Fixture { name: String, vm: Box<Vm> },
    Live {
        writes: Writes,
        /// Players to start from; empty: discover with mDNS.
        seeds: Vec<SocketAddrV4>,
    },
}

impl Launch {
    /// Reads the environment, every `DIAL_` variable once.
    ///
    /// # Errors
    ///
    /// When `DIAL_STATE` names no fixture, `DIAL_SEED` holds something that is not an IPv4
    /// address, or `DIAL_QUIT_AFTER_MS` is not a number.
    pub fn from_env(started: Instant) -> anyhow::Result<Self> {
        Self::from_vars(started, |name| std::env::var_os(name))
    }

    /// [`Self::from_env`] over `lookup` rather than the process environment.
    fn from_vars(
        started: Instant,
        lookup: impl Fn(&str) -> Option<OsString>,
    ) -> anyhow::Result<Self> {
        let var = |name| {
            lookup(name)
                .and_then(|value| value.into_string().ok())
                .filter(|value| !value.is_empty())
        };
        let mode = match var("DIAL_STATE") {
            Some(name) => {
                let Some(vm) = fixture(&name) else {
                    bail!(
                        "DIAL_STATE={name:?} is not a fixture (one of {})",
                        fixture_names().join(", ")
                    );
                };
                Mode::Fixture {
                    name,
                    vm: Box::new(vm),
                }
            }
            None => Mode::Live {
                // Not `var`: an empty value must still keep writes off, `DIAL_READ_ONLY=$UNSET`.
                writes: writes(lookup("DIAL_READ_ONLY").as_deref()),
                seeds: var("DIAL_SEED")
                    .as_deref()
                    .map(seeds)
                    .transpose()?
                    .unwrap_or_default(),
            },
        };
        let window = shell::Options::from_vars(&lookup);
        let window = shell::Options {
            remember: window.remember && matches!(mode, Mode::Live { .. }),
            ..window
        };
        let quit_after = var("DIAL_QUIT_AFTER_MS")
            .map(|raw| {
                raw.trim()
                    .parse::<u64>()
                    .map(Duration::from_millis)
                    .with_context(|| format!("DIAL_QUIT_AFTER_MS={raw:?} is not milliseconds"))
            })
            .transpose()?;
        Ok(Self {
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

/// dial-kit's fixture `name`, else, in a `shot` build, the household scene of that name.
fn fixture(name: &str) -> Option<Vm> {
    let fixture = fixtures::fixture(name);
    #[cfg(feature = "shot")]
    let fixture = fixture.or_else(|| crate::scenes::scene(name));
    fixture
}

fn fixture_names() -> Vec<&'static str> {
    let names = fixtures::NAMES.iter();
    #[cfg(feature = "shot")]
    let names = names.chain(crate::scenes::NAMES);
    names.copied().collect()
}

/// `DIAL_READ_ONLY`: set to any value, empty and `0` included, it keeps every write off the
/// speakers; only an unset variable writes.
const fn writes(read_only: Option<&OsStr>) -> Writes {
    match read_only {
        None => Writes::Live,
        Some(_) => Writes::DryRun,
    }
}

/// `DIAL_SEED`: comma-separated players, `198.51.100.21` or `198.51.100.21:1400`.
fn seeds(raw: &str) -> anyhow::Result<Vec<SocketAddrV4>> {
    raw.split(',')
        .map(str::trim)
        .filter(|seed| !seed.is_empty())
        .map(|seed| {
            let with_port = if seed.contains(':') {
                seed.to_owned()
            } else {
                format!("{seed}:{PLAYER_PORT}")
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
                .with_context(|| format!("DIAL_SEED entry {seed:?} is not an IPv4 player address"))
        })
        .collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic, reason = "assertions")]
mod tests {
    use super::*;
    use rstest::rstest;

    /// A launch from exactly the variables in `vars`.
    fn launch(vars: &[(&str, &str)]) -> Launch {
        Launch::from_vars(Instant::now(), |name| {
            vars.iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| OsString::from(value))
        })
        .unwrap()
    }

    /// `DIAL_READ_ONLY=$X` with `X` unset must not write to speakers people are listening to.
    #[rstest]
    #[case::unset(None, Writes::Live)]
    #[case::empty(Some(""), Writes::DryRun)]
    #[case::zero(Some("0"), Writes::DryRun)]
    #[case::one(Some("1"), Writes::DryRun)]
    #[case::anything(Some("yes"), Writes::DryRun)]
    fn read_only_whenever_set(#[case] raw: Option<&str>, #[case] expected: Writes) {
        let vars: Vec<(&str, &str)> = raw.map(|raw| ("DIAL_READ_ONLY", raw)).into_iter().collect();
        let Mode::Live { writes, .. } = launch(&vars).mode else {
            panic!("no DIAL_STATE starts the household");
        };
        assert_eq!(writes, expected);
    }

    /// A fixture or a shot must leave the size the user last chose alone.
    #[rstest]
    #[case::live(&[], true)]
    #[case::fixture(&[("DIAL_STATE", "main")], false)]
    #[case::shot(&[("DIAL_SHOT", "/tmp/main.png")], false)]
    fn only_a_live_launch_remembers_the_size(
        #[case] vars: &[(&str, &str)],
        #[case] remember: bool,
    ) {
        assert_eq!(launch(vars).window.remember, remember);
    }

    #[rstest]
    #[case::bare("198.51.100.21", &["198.51.100.21:1400"])]
    #[case::port("127.0.0.1:1401", &["127.0.0.1:1401"])]
    #[case::list("198.51.100.21, 198.51.100.22:1400,", &["198.51.100.21:1400", "198.51.100.22:1400"])]
    fn seeds_default_to_the_player_port(#[case] raw: &str, #[case] expected: &[&str]) {
        let expected: Vec<SocketAddrV4> = expected.iter().map(|s| s.parse().unwrap()).collect();
        assert_eq!(seeds(raw).unwrap(), expected);
    }

    #[test]
    fn seed_that_is_not_an_address_names_itself() {
        let err = seeds("living-room.invalid:x").unwrap_err();
        assert!(err.to_string().contains("living-room.invalid:x"), "{err}");
    }
}
