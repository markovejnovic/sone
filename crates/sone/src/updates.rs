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
use sone_kit::{
    persist,
    updates::{self, Failure, Updates},
};
use sone_update::{Found, INSTALLS_WHILE_RUNNING, ReleaseError, Source, Staged};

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
    /// A newer release that would not install, perhaps when an earlier run quit.
    uninstalled: Option<Version>,
    /// Why the last check came to nothing.
    unchecked: Option<Failure>,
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
    let saved = persist::load();
    let on = saved.as_ref().is_none_or(|saved| saved.automatic_updates);
    let uninstalled = saved.and_then(|saved| still_missing(&saved.failed_update?));
    let updater = cx.new(|cx| Updater::new(exe, on, uninstalled, cx));
    cx.set_global(Running { _updater: updater });
}

impl Updater {
    fn new(exe: PathBuf, on: bool, uninstalled: Option<Version>, cx: &mut Context<Self>) -> Self {
        let subscriptions = [
            cx.observe_global::<Updates>(Self::follow_switch),
            cx.on_app_quit(|updater, cx| {
                updater.install(cx);
                async {}
            }),
        ];
        let updater = Self {
            exe,
            newest: this_version(),
            staged: None,
            uninstalled,
            unchecked: None,
            on,
            watch: on.then(|| Self::watch(cx)),
            _subscriptions: subscriptions,
        };
        updater.tell(cx);
        updater
    }

    /// Shows the user where updates stand.
    fn tell(&self, cx: &mut App) {
        let uninstalled = self.uninstalled.as_ref();
        let failure = uninstalled
            .map(|version| Failure::Install(version.to_string().into()))
            .or_else(|| self.unchecked.clone())
            .filter(|_| self.on);
        let updates = Updates {
            automatic: self.on,
            failure,
        };
        if updates::current(cx) != Some(&updates) {
            cx.set_global(updates);
            cx.refresh_windows();
        }
    }

    fn follow_switch(&mut self, cx: &mut Context<Self>) {
        let on = cx.global::<Updates>().automatic;
        if on == self.on {
            return;
        }
        self.on = on;
        persist::update(|saved| saved.automatic_updates = on);
        self.newest = this_version();
        self.staged = None;
        self.unchecked = None;
        self.watch = on.then(|| Self::watch(cx));
        self.tell(cx);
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

    fn check(&self, cx: &Context<Self>) -> Task<Result<Found, ReleaseError>> {
        let (exe, newest) = (self.exe.clone(), self.newest.clone());
        cx.background_spawn(async move { sone_update::check(&Source::github(), &exe, &newest) })
    }

    fn receive(&mut self, found: Result<Found, ReleaseError>, cx: &mut Context<Self>) {
        self.unchecked = found.as_ref().err().map(failure);
        match found {
            Ok(Found::Nothing) => {
                log::debug!("Sone {} is the latest", self.newest);
                if self.staged.is_none() {
                    self.uninstalled = None;
                }
            }
            Ok(Found::Staged(staged)) => {
                log::info!("downloaded Sone {}", staged.version());
                self.newest = staged.version().clone();
                self.staged = Some(staged);
                if INSTALLS_WHILE_RUNNING {
                    self.install(cx);
                }
            }
            Ok(Found::ByHand { version, reason }) => {
                log::warn!("Sone {version} is out, but cannot replace this one: {reason}");
                self.uninstalled = Some(version);
            }
            Err(err) => log::warn!("could not check for a newer Sone: {err}"),
        }
        self.tell(cx);
    }

    /// Installs the update, if there is one, and returns where it is now.
    fn install(&mut self, cx: &mut App) -> Option<PathBuf> {
        let staged = self.staged.take()?;
        let version = staged.version().clone();
        let installed = staged.install();
        match &installed {
            Ok(_) => {
                log::info!("installed Sone {version} for the next launch");
                self.uninstalled = None;
            }
            Err(err) => {
                log::warn!("could not install Sone {version}: {err}");
                self.newest = this_version();
                self.uninstalled = Some(version);
            }
        }
        let failed = self.uninstalled.as_ref().map(Version::to_string);
        persist::update(|saved| saved.failed_update = failed);
        self.tell(cx);
        installed.ok()
    }

    #[cfg(target_os = "macos")]
    fn restart_unseen(&mut self, cx: &mut Context<Self>) {
        if self.staged.is_none() || !is_unseen(cx) {
            return;
        }
        let Some(app) = self.install(cx) else {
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

/// The saved `version`, unless the user has since installed it or a newer one by hand.
fn still_missing(version: &str) -> Option<Version> {
    let version = version.parse().ok()?;
    (version > this_version()).then_some(version)
}

const fn failure(err: &ReleaseError) -> Failure {
    match err {
        ReleaseError::Fetch { .. } => Failure::Check,
        ReleaseError::NotASignature { .. }
        | ReleaseError::OtherDownload { .. }
        | ReleaseError::Forged { .. } => Failure::Signature,
    }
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
    use gpui::TestAppContext;
    use rstest::rstest;
    use sone_update::InstallError;

    use super::*;

    const HOUR: i64 = 3600;

    fn by_hand(version: Version) -> Found {
        Found::ByHand {
            version,
            reason: InstallError::Layout("Sone".into()),
        }
    }

    fn forged() -> Result<Found, ReleaseError> {
        Err(ReleaseError::OtherDownload {
            asset: "Sone".into(),
            comment: String::new(),
        })
    }

    #[gpui::test]
    fn a_release_that_would_not_install_is_told_until_there_is_none(cx: &mut TestAppContext) {
        let missing = Failure::Install("9.0.0".into());
        let steps = [
            (forged(), Some(Failure::Signature)),
            (Ok(by_hand(Version::new(9, 0, 0))), Some(missing.clone())),
            (forged(), Some(missing)),
            (Ok(Found::Nothing), None),
        ];
        let updater = cx.new(|cx| Updater::new(PathBuf::new(), false, None, cx));
        updater.update(cx, |updater, _| updater.on = true);
        for (found, failure) in steps {
            updater.update(cx, |updater, cx| updater.receive(found, cx));
            cx.read(|cx| assert_eq!(cx.global::<Updates>().failure, failure));
        }
    }

    #[rstest]
    #[case::newer("9.0.0", Some(Version::new(9, 0, 0)))]
    #[case::installed_by_hand(env!("CARGO_PKG_VERSION"), None)]
    #[case::not_a_version("latest", None)]
    fn an_update_is_missing_until_it_is_installed(
        #[case] saved: &str,
        #[case] missing: Option<Version>,
    ) {
        assert_eq!(still_missing(saved), missing);
    }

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
