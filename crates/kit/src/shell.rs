//! dial's one window: its size limits, the theme, the remembered size, quitting, and the
//! screenshot hook (design.md section 1, docs/architecture.md section 7).
//!
//! dial is dark whatever the system's appearance: [`open`] sets the [`Theme`] global once and
//! puts the app in AppKit's dark appearance, so the traffic lights and tooltips match. It wraps
//! the caller's root view in a small `Shell` view that owns the window's bounds observer, which
//! saves the content size 1 s after the last change. A pending size is also saved when
//! the window closes or the app quits. Closing the window quits the app.

use std::{cell::Cell, ffi::OsString, rc::Rc, time::Duration};

use gpui::{
    AnyView, App, AppContext as _, Bounds, Context, IntoElement, Pixels, Point, Render, Size,
    Subscription, Task, TaskExt as _, TitlebarOptions, Window, WindowAppearance, WindowBounds,
    WindowOptions, point, px, size,
};

use crate::{mac, persist, persist::Saved, theme::Theme};

/// The smallest content size: the main display keeps 172 pt and every Sound page still fits.
pub const MIN_SIZE: Size<Pixels> = size(px(300.), px(420.));
/// The largest content size: wider, the keys become slabs; taller, the display looks empty.
pub const MAX_SIZE: Size<Pixels> = size(px(380.), px(600.));
/// The content size before anything was remembered.
pub const DEFAULT_SIZE: Size<Pixels> = size(px(320.), px(470.));

const TRAFFIC_LIGHTS: Point<Pixels> = point(px(14.), px(14.));
/// How long the size must stay put before it is saved; a live resize sends dozens of changes.
const SAVE_AFTER: Duration = Duration::from_secs(1);

/// `size` within [`MIN_SIZE`]..=[`MAX_SIZE`]. AppKit limits only the user's resizes.
#[must_use]
pub fn clamp(size: Size<Pixels>) -> Size<Pixels> {
    Size {
        width: size.width.clamp(MIN_SIZE.width, MAX_SIZE.width),
        height: size.height.clamp(MIN_SIZE.height, MAX_SIZE.height),
    }
}

/// How [`open`] sets up the window; [`Options::from_env`] reads them from the environment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    /// `DIAL_SIZE=WxH`: the content size at launch, clamped to the limits.
    pub size: Option<Size<Pixels>>,
    /// `DIAL_TRACE=1`: logs the window's limits as AppKit reports them.
    pub trace: bool,
    /// Loads the size from `state.json` and saves it there; off when `DIAL_SIZE` or `DIAL_SHOT`
    /// is set, so shots leave the saved state alone.
    pub remember: bool,
    /// `DIAL_SHOT` is set: this run takes a screenshot and quits, without coming to the front.
    pub shot: bool,
}

impl Options {
    /// Reads `DIAL_SIZE`, `DIAL_TRACE` and `DIAL_SHOT`, logging any value
    /// that does not parse.
    #[must_use]
    pub fn from_env() -> Self {
        Self::from_vars(|name| std::env::var_os(name))
    }

    /// [`Self::from_env`] over `lookup` rather than the process environment.
    #[must_use]
    pub fn from_vars(lookup: impl Fn(&str) -> Option<OsString>) -> Self {
        let var = |name| lookup(name).and_then(|value| value.into_string().ok());
        let size = var("DIAL_SIZE").and_then(|raw| {
            let size = parse_size(&raw);
            if size.is_none() {
                log::error!("DIAL_SIZE={raw:?} is not WxH (like 320x540); ignoring it");
            }
            size
        });
        if let Some(size) = size.filter(|size| clamp(*size) != *size) {
            let clamped = clamp(size);
            log::warn!(
                "DIAL_SIZE {}x{} is outside the limits; using {}x{}",
                f32::from(size.width),
                f32::from(size.height),
                f32::from(clamped.width),
                f32::from(clamped.height),
            );
        }
        let set = |name| lookup(name).is_some();
        Self {
            size,
            trace: var("DIAL_TRACE").is_some_and(|v| v == "1"),
            remember: !set("DIAL_SIZE") && !set("DIAL_SHOT"),
            shot: set("DIAL_SHOT"),
        }
    }
}

/// Opens dial's window with the root view `build_root` makes, brings dial to the front, and
/// quits when the window closes.
///
/// With the `shot` feature it also runs the `DIAL_SHOT` request of [`crate::shot`] under the
/// app's [`ShotPolicy`](crate::shot::ShotPolicy) global, live unless set. A shot does not bring
/// dial to the front: someone may be at the Mac.
pub fn open(
    cx: &mut App,
    options: Options,
    build_root: impl FnOnce(&mut Window, &mut App) -> AnyView + 'static,
) {
    cx.set_window_appearance(Some(WindowAppearance::Dark));
    cx.set_global(Theme::dark());
    let saved = if options.remember {
        persist::load()
    } else {
        None
    };
    let content = initial_size(options.size, saved.as_ref());
    let memory = options.remember.then(|| SizeMemory::new(content));
    if let Some(memory) = &memory {
        on_close_save(&memory.unsaved, cx);
    }
    cx.on_window_closed(|cx, _| cx.quit()).detach();
    let window_options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, content, cx))),
        window_min_size: Some(MIN_SIZE),
        titlebar: Some(TitlebarOptions {
            title: Some(crate::APP_NAME.into()),
            appears_transparent: true,
            traffic_light_position: Some(TRAFFIC_LIGHTS),
        }),
        ..WindowOptions::default()
    };
    cx.open_window(window_options, move |window, cx| {
        mac::limit_window(window, MAX_SIZE);
        mac::two_frame_buffers(window);
        if options.trace {
            match mac::report(window) {
                Some(report) => log::info!("window: {report}"),
                None => log::warn!("window: no NSWindow to report on"),
            }
        }
        let root = build_root(window, cx);
        if options.shot {
            schedule_shot(window, cx, options.trace);
        }
        cx.new(|cx| Shell::new(root, memory, window, cx))
    })
    .detach_and_log_err(cx);
    if !options.shot {
        cx.activate(true);
    }
}

/// The window's content size at launch: `DIAL_SIZE`, else the remembered size, else the
/// default; clamped to the limits.
fn initial_size(env: Option<Size<Pixels>>, saved: Option<&Saved>) -> Size<Pixels> {
    env.or_else(|| saved.map(Saved::size))
        .map_or(DEFAULT_SIZE, clamp)
}

/// Saves a pending size change when the window closes or the app quits, before the debounce.
fn on_close_save(unsaved: &Rc<Cell<Option<Size<Pixels>>>>, cx: &App) {
    let on_close = unsaved.clone();
    cx.on_window_closed(move |_, _| save_size(on_close.take()))
        .detach();
    let on_quit = unsaved.clone();
    cx.on_app_quit(move |_| {
        save_size(on_quit.take());
        async {}
    })
    .detach();
}

fn save_size(size: Option<Size<Pixels>>) {
    let Some(size) = size else { return };
    persist::update(|saved| {
        saved.width = f32::from(size.width);
        saved.height = f32::from(size.height);
    });
}

/// `320x540` as a content size; positive, finite numbers only.
fn parse_size(text: &str) -> Option<Size<Pixels>> {
    let (w, h) = text.trim().split_once(['x', 'X'])?;
    let (w, h): (f32, f32) = (w.trim().parse().ok()?, h.trim().parse().ok()?);
    (w.is_finite() && h.is_finite() && w > 0. && h > 0.).then(|| size(px(w), px(h)))
}

#[cfg(feature = "shot")]
fn schedule_shot(window: &Window, cx: &App, trace: bool) {
    use crate::shot::{ShotPolicy, ShotRequest};
    let policy = cx.try_global::<ShotPolicy>().copied().unwrap_or_default();
    match ShotRequest::from_env(policy, trace) {
        Ok(Some(request)) => request.schedule(window, cx),
        Ok(None) => {}
        Err(err) => {
            log::error!("{err}; no shot taken");
            cx.quit();
        }
    }
}

#[cfg(not(feature = "shot"))]
fn schedule_shot(_window: &Window, cx: &App, _trace: bool) {
    log::error!("DIAL_SHOT needs a build with `--features shot`; no shot taken");
    cx.quit();
}

/// The remembered size: what changed since the last save, and the save waiting to happen.
struct SizeMemory {
    /// The last size seen, so a window move does not count as a change.
    known: Size<Pixels>,
    /// A size not yet written, shared with the close and quit hooks.
    unsaved: Rc<Cell<Option<Size<Pixels>>>>,
    pending_save: Option<Task<()>>,
}

impl SizeMemory {
    fn new(known: Size<Pixels>) -> Self {
        Self {
            known,
            unsaved: Rc::default(),
            pending_save: None,
        }
    }
}

/// The window's root: owns its subscriptions and draws the caller's root view.
struct Shell {
    root: AnyView,
    memory: Option<SizeMemory>,
    _bounds: Subscription,
}

impl Shell {
    fn new(
        root: AnyView,
        memory: Option<SizeMemory>,
        window: &mut Window,
        cx: &Context<Self>,
    ) -> Self {
        let bounds = cx.observe_window_bounds(window, Self::bounds_changed);
        Self {
            root,
            memory,
            _bounds: bounds,
        }
    }

    fn bounds_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(memory) = &mut self.memory else {
            return;
        };
        let size = window.viewport_size();
        if size == memory.known {
            return;
        }
        memory.known = size;
        memory.unsaved.set(Some(size));
        let unsaved = memory.unsaved.clone();
        // Replacing the task drops, and so cancels, the previous wait.
        memory.pending_save = Some(cx.spawn(async move |_, cx| {
            cx.background_executor().timer(SAVE_AFTER).await;
            save_size(unsaved.take());
        }));
    }
}

impl Render for Shell {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        self.root.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    fn saved(width: f32, height: f32) -> Saved {
        Saved::new(size(px(width), px(height)))
    }

    #[rstest]
    #[case::nothing_saved(None, None, (320., 470.))]
    #[case::saved_in_range(None, Some(saved(340., 600.)), (340., 600.))]
    #[case::saved_too_big(None, Some(saved(1000., 1000.)), (380., 600.))]
    #[case::saved_too_small(None, Some(saved(100., -5.)), (300., 420.))]
    #[case::saved_mixed(None, Some(saved(250., 700.)), (300., 600.))]
    #[case::env_wins(Some(size(px(300.), px(480.))), Some(saved(340., 560.)), (300., 480.))]
    #[case::env_clamped(Some(size(px(400.), px(500.))), None, (380., 500.))]
    fn launch_size_is_clamped_to_the_limits(
        #[case] env: Option<Size<Pixels>>,
        #[case] saved: Option<Saved>,
        #[case] (w, h): (f32, f32),
    ) {
        assert_eq!(initial_size(env, saved.as_ref()), size(px(w), px(h)));
    }

    #[rstest]
    #[case::plain("320x540", Some((320., 540.)))]
    #[case::spaced(" 300 X 480 ", Some((300., 480.)))]
    #[case::fractional("320.5x540", Some((320.5, 540.)))]
    #[case::one_number("320", None)]
    #[case::not_numbers("wide x tall", None)]
    #[case::zero("0x540", None)]
    #[case::not_finite("infx540", None)]
    fn dial_size_parses_w_by_h(#[case] text: &str, #[case] expected: Option<(f32, f32)>) {
        assert_eq!(parse_size(text), expected.map(|(w, h)| size(px(w), px(h))));
    }

    /// A shot or a forced size must leave the size the user last chose alone.
    #[rstest]
    #[case::nothing(&[], true)]
    #[case::sized(&[("DIAL_SIZE", "300x480")], false)]
    #[case::shot(&[("DIAL_SHOT", "/tmp/x.png")], false)]
    #[case::trace_only(&[("DIAL_TRACE", "1")], true)]
    fn options_remember_only_a_plain_launch(#[case] vars: &[(&str, &str)], #[case] remember: bool) {
        let options = Options::from_vars(|name| {
            vars.iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| OsString::from(value))
        });
        assert_eq!(options.remember, remember);
    }
}
