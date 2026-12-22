pub mod mac;

use std::{
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::Instant,
};

use gpui::Window;

pub static RENDERS: AtomicU64 = AtomicU64::new(0);
pub static PAINTS: AtomicU64 = AtomicU64::new(0);

pub fn renders() -> u64 {
    RENDERS.load(Ordering::Relaxed)
}
pub fn paints() -> u64 {
    PAINTS.load(Ordering::Relaxed)
}

/// A zero-size element that counts how often the window actually paints.
pub fn paint_counter() -> impl gpui::IntoElement {
    use gpui::Styled as _;
    gpui::canvas(
        |_, _, _| {},
        |_, _, _, _| {
            PAINTS.fetch_add(1, Ordering::Relaxed);
        },
    )
    .size_0()
}

pub fn log(start: Instant, msg: impl AsRef<str>) {
    println!("[{:>6} ms] {}", start.elapsed().as_millis(), msg.as_ref());
}

/// Saves what the window shows right now (GPUI's own content, without the AppKit traffic
/// lights) to a PNG, without Screen Recording permission.
#[cfg(feature = "shot")]
pub fn shot(window: &Window, path: impl Into<PathBuf>) -> anyhow::Result<PathBuf> {
    let path = path.into();
    let image = window.render_to_image()?;
    image.save(&path)?;
    Ok(path)
}

#[cfg(not(feature = "shot"))]
pub fn shot(_window: &Window, _path: impl Into<PathBuf>) -> anyhow::Result<PathBuf> {
    anyhow::bail!("built without the `shot` feature")
}

/// Lays out and paints the window now, as the display link would. GPUI only draws on
/// display-link ticks, and macOS stops those while the window is occluded (another window on
/// top, minimised, display asleep, screen locked); this draws anyway, e.g. before a shot.
pub fn force_draw(window: &mut Window, cx: &mut gpui::App) {
    window.refresh();
    let arena = window.draw(cx);
    arena.clear(cx);
}

/// Whether macOS considers any part of the window visible (GPUI's display link runs only then).
pub fn is_visible(window: &Window) -> bool {
    mac::ns_window(window).is_some_and(|w| {
        w.occlusionState()
            .contains(objc2_app_kit::NSWindowOcclusionState::Visible)
    })
}
