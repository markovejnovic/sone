#[cfg(any(test, target_os = "ios"))]
mod demo;
mod dispatch;
#[cfg(test)]
mod fixtures_match;
mod here;
mod launch;
mod present;
mod root;
#[cfg(any(test, feature = "shot", target_os = "ios"))]
mod scenes;
mod ui_state;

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

actions!(sone_app, [About, EnterStatusIcon]);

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
    });
    Ok(())
}

fn menus(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(about);
    cx.bind_keys([KeyBinding::new(secondary!("q"), Quit, None)]);
    cx.on_action(enter_status_icon);
    let mut items = vec![
        MenuItem::action(format!("About {APP_NAME}"), About),
        MenuItem::separator(),
        MenuItem::action("Search Again", SearchAgain),
    ];
    items.extend(status_icon::ENTER_LABEL.map(|label| MenuItem::action(label, EnterStatusIcon)));
    items.extend([
        MenuItem::separator(),
        MenuItem::action(format!("Quit {APP_NAME}"), Quit),
    ]);
    cx.set_menus([Menu::new(APP_NAME).items(items)]);
}

fn enter_status_icon(_: &EnterStatusIcon, cx: &mut App) {
    let Some(window) = cx.windows().into_iter().next() else {
        return;
    };
    // The action arrives inside an update of the window it came from.
    cx.defer(move |cx| {
        if let Err(err) = window.update(cx, |_, window, cx| status_icon::turn_on(window, cx)) {
            log::warn!("could not turn the status icon on: {err}");
        }
    });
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
