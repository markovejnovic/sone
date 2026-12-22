//! dial: a calculator-sized remote for the Sonos speakers on this network.
//!
//! `main` sets up logging, the key bindings and the menus, and opens the one window with a
//! [`root::Root`]: the view that turns the household into view models ([`present`]) and the
//! screen's intents into commands ([`dispatch`]). See docs/architecture.md section 9 for the
//! environment variables that make fixture shots and read-only live runs.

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

use dial_kit::{APP_NAME, shell, shot::ShotPolicy};
use dial_screens::{Quit, SearchAgain};
use dial_sonos::{Config, Household};
use gpui::{App, AppContext as _, KeyBinding, Menu, MenuItem, PromptLevel, actions};

use crate::{
    launch::{Launch, Mode},
    root::{Feed, Root},
};

/// What logs when `RUST_LOG` says nothing.
const DEFAULT_LOG: &str = "warn,dial=info,dial_sonos=info";

actions!(
    dial_app,
    [
        /// Shows the version.
        About,
    ]
);

fn main() -> anyhow::Result<()> {
    let started = Instant::now();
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
            // Started before GPUI, so discovery overlaps the window opening (about 90 ms).
            Feed::Household(Household::start(Config {
                seeds,
                ..Config::new(writes)
            }))
        }
    };
    // Live shots wait for discovery and refuse synthetic input: people are listening. Only a
    // fixture, which reaches no speaker, takes `DIAL_POINTER`.
    let policy = match feed {
        Feed::Fixture(_) => ShotPolicy::FIXTURE,
        Feed::Household(_) => ShotPolicy::LIVE,
    };
    gpui_platform::application().run(move |cx: &mut App| {
        dial_screens::bind_keys(cx);
        menus(cx);
        cx.set_global(policy);
        shell::open(cx, window, move |window, cx| {
            cx.new(|cx| Root::new(feed, timing, window, cx)).into()
        });
    });
    Ok(())
}

/// The app menu: `About dial`, `Search Again`, `Quit dial`.
fn menus(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(about);
    // Quitting works with or without the screen focused.
    cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
    cx.set_menus([Menu::new(APP_NAME).items([
        MenuItem::action(format!("About {APP_NAME}"), About),
        MenuItem::separator(),
        // Looks for the speakers again and re-reads every room; ⌘R in the screen.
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
        // The answer is only OK; nothing waits for it.
        drop(window.prompt(PromptLevel::Info, APP_NAME, Some(&detail), &["OK"], cx));
    });
    if let Err(err) = shown {
        log::warn!("could not show About: {err}");
    }
}
