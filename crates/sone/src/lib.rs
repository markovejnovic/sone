mod dispatch;
#[cfg(test)]
mod fixtures_match;
mod here;
mod launch;
mod present;
mod root;
#[cfg(any(test, feature = "shot"))]
mod scenes;
mod ui_state;

use std::time::Instant;

use gpui::{App, AppContext as _, KeyBinding, Menu, MenuItem, PromptLevel, actions};
use sone_kit::{APP_NAME, shell, shot::ShotPolicy};
use sone_screens::{Quit, SearchAgain};
use sone_sonos::{Config, Household};

use crate::{
    launch::{Launch, Mode},
    root::{Feed, Root},
};

#[cfg(not(target_os = "android"))]
const DEFAULT_LOG: &str = "warn,sone=info,sone_sonos=info";

actions!(sone_app, [About,]);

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
    let policy = match feed {
        Feed::Fixture(_) => ShotPolicy::FIXTURE,
        Feed::Household(_) => ShotPolicy::LIVE,
    };
    gpui_platform::application().run(move |cx: &mut App| {
        sone_screens::bind_keys(cx);
        menus(cx);
        cx.set_global(policy);
        shell::open(cx, window, move |window, cx| {
            cx.new(|cx| Root::new(feed, timing, window, cx)).into()
        });
    });
    Ok(())
}

fn menus(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(about);
    cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
    cx.set_menus([Menu::new(APP_NAME).items([
        MenuItem::action(format!("About {APP_NAME}"), About),
        MenuItem::separator(),
        MenuItem::action("Search Again", SearchAgain),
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
