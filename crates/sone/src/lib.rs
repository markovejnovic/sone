#[cfg(any(test, target_vendor = "apple"))]
mod demo;
mod dispatch;
#[cfg(test)]
mod fixtures_match;
mod here;
mod launch;
mod present;
mod root;
#[cfg(any(test, feature = "shot", target_vendor = "apple"))]
mod scenes;
mod ui_state;
#[cfg(feature = "updater")]
mod updates;

use std::time::Instant;

use gpui::{App, AppContext as _, KeyBinding, Menu, MenuItem, PromptLevel, actions};
use sone_kit::{APP_NAME, secondary, shell, status_icon};
use sone_screens::{Quit, SearchAgain};
use sone_sonos::{Config, Household};

use crate::{
    launch::{Launch, Mode},
    root::{Feed, Root},
};

#[cfg(not(target_os = "android"))]
const DEFAULT_LOG: &str = "warn,sone=info,sone_sonos=info";

actions!(sone_app, [About,]);
#[cfg(target_os = "macos")]
actions!(sone_app, [ToggleDemo, PrivacyPolicy]);

#[cfg(target_vendor = "apple")]
const PRIVACY_URL: &str = "https://github.com/markovejnovic/sone/blob/main/PRIVACY.md";

pub fn run() -> anyhow::Result<()> {
    let started = Instant::now();
    #[cfg(not(target_os = "android"))]
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or(DEFAULT_LOG))
        .format_timestamp_millis()
        .init();
    let Launch {
        mode,
        timing,
        window,
        #[cfg(feature = "updater")]
        updates,
    } = Launch::from_env(started)?;
    let feed = match mode {
        Mode::Fixture { name, vm } => {
            log::info!("fixture {name}: no household, no network");
            Feed::Fixture(vm)
        }
        Mode::Live { writes, seeds } => {
            log::info!("live household: writes {writes:?}, {} seed(s)", seeds.len());
            Feed::Household(Household::start(Config {
                seeds,
                ..Config::new(writes)
            }))
        }
    };
    let app = gpui_platform::application();
    // Asked only while no window is on screen. A hidden one returns with activation instead.
    app.on_reopen(status_icon::reopen);
    app.run(move |cx: &mut App| {
        #[cfg(target_os = "ios")]
        gpui_platform_ios::ios::set_status_bar_style(
            gpui_platform_ios::StatusBarContentStyle::Light,
        );
        sone_screens::bind_keys(cx);
        menus(cx);
        shell::open(cx, window, move |window, cx| {
            cx.new(|cx| Root::new(feed, timing, window, cx)).into()
        });
        #[cfg(feature = "updater")]
        if updates {
            updates::start(cx);
        }
    });
    Ok(())
}

fn menus(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(about);
    #[cfg(target_os = "macos")]
    cx.on_action(|_: &PrivacyPolicy, cx| cx.open_url(PRIVACY_URL));
    cx.bind_keys([KeyBinding::new(secondary!("q"), Quit, None)]);
    install_menu(cx, false);
}

fn install_menu(cx: &App, demo: bool) {
    cx.set_menus([Menu::new(APP_NAME).items([
        MenuItem::action(format!("About {APP_NAME}"), About),
        #[cfg(target_os = "macos")]
        MenuItem::action("Privacy Policy", PrivacyPolicy),
        MenuItem::separator(),
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        MenuItem::action("Settings…", sone_screens::Settings),
        MenuItem::action("Rescan Network", SearchAgain).disabled(demo),
        #[cfg(target_os = "macos")]
        MenuItem::action(if demo { "Exit Demo" } else { "Try Demo" }, ToggleDemo),
        MenuItem::separator(),
        MenuItem::action(format!("Quit {APP_NAME}"), Quit),
    ])]);
}

fn about(_: &About, cx: &mut App) {
    let Some(window) = cx.windows().into_iter().next() else {
        return;
    };
    let detail = format!(
        "Version {}. A calculator-sized remote for the Sonos speakers on this network.",
        env!("CARGO_PKG_VERSION")
    );
    let shown = window.update(cx, |_, window, cx| {
        drop(window.prompt(PromptLevel::Info, APP_NAME, Some(&detail), &["OK"], cx));
    });
    if let Err(err) = shown {
        log::warn!("could not show About: {err}");
    }
}
