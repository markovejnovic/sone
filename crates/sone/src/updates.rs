//! Keeps a Sone that came from GitHub up to date, out of the user's sight.
//!
//! A newer release is installed as soon as it is safe to, for the next launch to use. Behind a
//! status icon Sone may run for months, so there it also restarts, while its window is hidden.

use std::{
    env,
    path::PathBuf,
    time::{Duration, SystemTime},
};

use gpui::{App, AppContext as _, Context, Entity, Global, Subscription, Task};
use semver::Version;
use sone_kit::{persist, updates::Updates};
use sone_update::{CheckError, Found, INSTALLS_WHILE_RUNNING, Source, Staged};

const CHECK_EVERY: Duration = Duration::from_hours(24);
/// Between looks at whether a check is due or an update can go in.
///
/// It is also how soon a failed check is repeated, and the least time between two restarts, which
/// matters if a release ever misstates its version.
const LOOK_EVERY: Duration = Duration::from_hours(1);

struct Updater {
    exe: PathBuf,
    /// The newest release seen, counting this build and `staged`.
    newest: Version,
    staged: Option<Staged>,
    on: bool,
    watch: Option<Task<()>>,
    _subscriptions: [Subscription; 2],
}

/// Keeps the updater for as long as the app runs.
struct Running {
    _updater: Entity<Updater>,
}

impl Global for Running {}

pub fn start(cx: &mut App) {
    let exe = match env::current_exe() {
        Ok(exe) => exe,
        Err(err) => {
            log::warn!("could not find where Sone is: {err}; it will not update itself");
            return;
        }
    };
    let on = persist::load().is_none_or(|saved| saved.automatic_updates);
    cx.set_global(Updates::Automatic(on));
    let updater = cx.new(|cx| Updater::new(exe, on, cx));
    cx.set_global(Running { _updater: updater });
}

impl Updater {
    fn new(exe: PathBuf, on: bool, cx: &mut Context<Self>) -> Self {
        let subscriptions = [
            cx.observe_global::<Updates>(Self::follow_switch),
            cx.on_app_quit(|updater, _| {
                updater.install();
                async {}
            }),
        ];
        Self {
            exe,
            newest: this_version(),
            staged: None,
            on,
            watch: on.then(|| Self::watch(cx)),
            _subscriptions: subscriptions,
        }
    }

    fn follow_switch(&mut self, cx: &mut Context<Self>) {
        let Updates::Automatic(on) = *cx.global() else {
            return;
        };
        if on == self.on {
            return;
        }
        self.on = on;
        persist::update(|saved| saved.automatic_updates = on);
        self.newest = this_version();
        self.staged = None;
        self.watch = on.then(|| Self::watch(cx));
    }

    fn watch(cx: &Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            let Ok(exe) = this.read_with(cx, |updater, _| updater.exe.clone()) else {
                return;
            };
            cx.background_spawn(async move { sone_update::sweep(&exe) })
                .await;
            let mut checked = None;
            loop {
                if is_due(checked, SystemTime::now()) {
                    let Ok(check) = this.update(cx, |updater, cx| updater.check(cx)) else {
                        return;
                    };
                    let found = check.await;
                    if found.is_ok() {
                        checked = Some(SystemTime::now());
                    }
                    this.update(cx, |updater, cx| updater.receive(found, cx))
                        .ok();
                }
                cx.background_executor().timer(LOOK_EVERY).await;
                #[cfg(target_os = "macos")]
                this.update(cx, Self::restart_unseen).ok();
            }
        })
    }

    fn check(&self, cx: &Context<Self>) -> Task<Result<Found, CheckError>> {
        let (exe, newest) = (self.exe.clone(), self.newest.clone());
        cx.background_spawn(async move { sone_update::check(&Source::github(), &exe, &newest) })
    }

    fn receive(&mut self, found: Result<Found, CheckError>, cx: &mut Context<Self>) {
        match found {
            Ok(Found::Nothing) => log::debug!("Sone {} is the latest", self.newest),
            Ok(Found::Staged(staged)) => {
                log::info!("downloaded Sone {}", staged.version());
                self.newest = staged.version().clone();
                self.staged = Some(staged);
                if INSTALLS_WHILE_RUNNING {
                    self.install();
                }
            }
            Ok(Found::ByHand { version, reason }) => {
                log::warn!("Sone {version} is out, but cannot replace this one: {reason}");
                cx.set_global(Updates::ByHand(version.to_string().into()));
            }
            Err(err) => log::warn!("could not check for a newer Sone: {err}"),
        }
    }

    /// Installs the update, if there is one, and returns where it is now.
    fn install(&mut self) -> Option<PathBuf> {
        let staged = self.staged.take()?;
        let version = staged.version().clone();
        match staged.install() {
            Ok(place) => {
                log::info!("installed Sone {version} for the next launch");
                Some(place)
            }
            Err(err) => {
                log::warn!("could not install Sone {version}: {err}");
                self.newest = this_version();
                None
            }
        }
    }

    #[cfg(target_os = "macos")]
    fn restart_unseen(&mut self, cx: &mut Context<Self>) {
        if self.staged.is_none() || !is_unseen(cx) {
            return;
        }
        let Some(app) = self.install() else {
            return;
        };
        match sone_update::reopen_after_exit(&app) {
            Ok(()) => cx.quit(),
            Err(err) => log::warn!("could not restart Sone: {err}"),
        }
    }
}

/// Whether Sone is only an icon in the menu bar at the moment.
#[cfg(target_os = "macos")]
fn is_unseen(cx: &mut App) -> bool {
    sone_kit::status_icon::is_on(cx)
        && cx.windows().into_iter().all(|window| {
            window
                .update(cx, |_, window, _| !window.is_visible())
                .unwrap_or(true)
        })
}

/// Goes by the calendar, because timers stop while a computer sleeps.
fn is_due(checked: Option<SystemTime>, now: SystemTime) -> bool {
    checked
        .and_then(|checked| now.duration_since(checked).ok())
        .is_none_or(|since| since >= CHECK_EVERY)
}

#[expect(clippy::expect_used, reason = "Cargo has already read this version")]
fn this_version() -> Version {
    env!("CARGO_PKG_VERSION")
        .parse()
        .expect("a Cargo package has a semantic version")
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    const HOUR: i64 = 3600;

    #[rstest]
    #[case::never_checked(None, true)]
    #[case::just_now(Some(0), false)]
    #[case::an_hour_short(Some(23 * HOUR), false)]
    #[case::a_day(Some(24 * HOUR), true)]
    #[case::the_clock_went_back(Some(-HOUR), true)]
    fn a_check_is_due_once_a_day(#[case] seconds_ago: Option<i64>, #[case] due: bool) {
        let now = SystemTime::UNIX_EPOCH + CHECK_EVERY * 365;
        let checked = seconds_ago.map(|ago| {
            let by = Duration::from_secs(ago.unsigned_abs());
            if ago < 0 { now + by } else { now - by }
        });
        assert_eq!(is_due(checked, now), due);
    }
}
