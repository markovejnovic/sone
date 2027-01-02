use std::{cell::Cell, ffi::OsString, rc::Rc, time::Duration};

use gpui::{
    AnyView, App, AppContext as _, Bounds, Context, Global, IntoElement, Pixels, Point, Render,
    Size, Subscription, Task, TitlebarOptions, Window, WindowAppearance, WindowBounds,
    WindowOptions, point, px, size,
};

use crate::{
    mac, persist,
    persist::Saved,
    shot::{ShotEnvError, ShotPolicy, ShotRequest},
    status_icon,
    theme::Theme,
};

pub const MIN_SIZE: Size<Pixels> = size(px(300.), px(420.));
pub const MAX_SIZE: Size<Pixels> = size(px(380.), px(600.));
pub const DEFAULT_SIZE: Size<Pixels> = size(px(320.), px(470.));

const TRAFFIC_LIGHTS: Point<Pixels> = point(px(14.), px(14.));
const SAVE_AFTER: Duration = Duration::from_secs(1);

#[must_use]
pub fn clamp(size: Size<Pixels>) -> Size<Pixels> {
    Size {
        width: size.width.clamp(MIN_SIZE.width, MAX_SIZE.width),
        height: size.height.clamp(MIN_SIZE.height, MAX_SIZE.height),
    }
}

/// How to open the window, as the `SONE_` variables ask.
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    /// The size asked for, already inside the limits, `None` for the saved or default one.
    pub size: Option<Size<Pixels>>,
    pub trace: bool,
    /// Whether to start from the saved size and save the next one.
    pub remember: bool,
    pub shot: Option<ShotRequest>,
}

#[derive(Debug, PartialEq, thiserror::Error)]
pub enum OptionsError {
    #[error("SONE_SIZE={0:?} is not WxH (like 320x540)")]
    Size(String),
    #[error(transparent)]
    Shot(#[from] ShotEnvError),
}

impl Options {
    pub fn from_env(policy: ShotPolicy) -> Result<Self, OptionsError> {
        Self::from_vars(policy, |name| std::env::var_os(name))
    }

    pub fn from_vars(
        policy: ShotPolicy,
        lookup: impl Fn(&str) -> Option<OsString>,
    ) -> Result<Self, OptionsError> {
        let var = |name| lookup(name).and_then(|value| value.into_string().ok());
        let size = var("SONE_SIZE").map(|raw| limited_size(&raw)).transpose()?;
        let shot = ShotRequest::from_vars(policy, &lookup)?;
        Ok(Self {
            size,
            trace: var("SONE_TRACE").is_some_and(|v| v == "1"),
            remember: size.is_none() && shot.is_none(),
            shot,
        })
    }
}

fn limited_size(raw: &str) -> Result<Size<Pixels>, OptionsError> {
    let asked = parse_size(raw).ok_or_else(|| OptionsError::Size(raw.to_owned()))?;
    let size = clamp(asked);
    if size != asked {
        log::warn!(
            "SONE_SIZE {}x{} is outside the limits; using {}x{}",
            f32::from(asked.width),
            f32::from(asked.height),
            f32::from(size.width),
            f32::from(size.height),
        );
    }
    Ok(size)
}

/// Height the window has beyond the one its owner sized it to, for the rows of room tiles.
#[derive(Clone, Copy, Default)]
struct Grown(Pixels);

impl Global for Grown {}

pub fn grown(cx: &App) -> Pixels {
    cx.try_global::<Grown>().map_or(px(0.), |grown| grown.0)
}

/// Makes `window` `extra` taller than its owner left it.
pub fn grow(window: &mut Window, cx: &mut App, extra: Pixels) {
    let by = extra - grown(cx);
    if by == px(0.) {
        return;
    }
    cx.set_global(Grown(extra));
    mac::limit_window(
        window,
        size(MIN_SIZE.width, MIN_SIZE.height + extra),
        size(MAX_SIZE.width, MAX_SIZE.height + extra),
    );
    let now = window.viewport_size();
    window.resize(size(now.width, now.height + by));
}

pub fn open(
    cx: &mut App,
    options: Options,
    build_root: impl FnOnce(&mut Window, &mut App) -> AnyView + 'static,
) {
    let Options {
        size,
        trace,
        remember,
        shot,
    } = options;
    let activate = shot.is_none();
    cx.set_window_appearance(Some(WindowAppearance::Dark));
    cx.set_global(Theme::dark());
    cx.set_reduce_motion(mac::reduce_motion());
    let saved = if remember { persist::load() } else { None };
    let content = initial_size(size, saved.as_ref());
    let in_status_icon = status_icon::SUPPORTED && saved.is_some_and(|saved| saved.status_icon);
    let memory = remember.then(|| SizeMemory::new(content));
    if let Some(memory) = &memory {
        on_close_save(&memory.unsaved, cx);
    }
    cx.on_window_closed(|cx, _| cx.quit()).detach();
    let window_options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, content, cx))),
        window_min_size: Some(MIN_SIZE),
        app_id: Some(crate::APP_ID.into()),
        titlebar: Some(TitlebarOptions {
            title: Some(crate::APP_NAME.into()),
            appears_transparent: !cfg!(windows),
            traffic_light_position: Some(TRAFFIC_LIGHTS),
        }),
        // Behind a status icon the window waits, unseen, for the icon to be clicked.
        show: !in_status_icon,
        focus: !in_status_icon,
        ..WindowOptions::default()
    };
    let opening = cx.open_window(window_options, move |window, cx| {
        mac::limit_window(window, MIN_SIZE, MAX_SIZE);
        if trace {
            match mac::report(window) {
                Some(report) => log::info!("window: {report}"),
                None => log::warn!("window: no NSWindow to report on"),
            }
        }
        if in_status_icon {
            status_icon::enter(window, cx);
        }
        let root = build_root(window, cx);
        #[cfg(feature = "shot")]
        if let Some(shot) = shot {
            shot.schedule(trace, window, cx);
        }
        cx.new(|cx| Shell::new(root, memory, window, cx))
    });
    cx.spawn(async move |cx| {
        if let Err(err) = opening.await {
            log::error!("could not open the window: {err:#}");
            cx.update(|cx| cx.quit());
        }
    })
    .detach();
    if activate && !in_status_icon {
        cx.activate(true);
    }
}

fn initial_size(env: Option<Size<Pixels>>, saved: Option<&Saved>) -> Size<Pixels> {
    env.or_else(|| saved.map(Saved::size).map(clamp))
        .unwrap_or(DEFAULT_SIZE)
}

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

fn parse_size(text: &str) -> Option<Size<Pixels>> {
    let (w, h) = text.trim().split_once(['x', 'X'])?;
    let (w, h): (f32, f32) = (w.trim().parse().ok()?, h.trim().parse().ok()?);
    (w.is_finite() && h.is_finite() && w > 0. && h > 0.).then(|| size(px(w), px(h)))
}

struct SizeMemory {
    known: Size<Pixels>,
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

struct Shell {
    root: AnyView,
    memory: Option<SizeMemory>,
    _bounds: Subscription,
    _activation: Subscription,
}

impl Shell {
    fn new(
        root: AnyView,
        memory: Option<SizeMemory>,
        window: &mut Window,
        cx: &Context<Self>,
    ) -> Self {
        let bounds = cx.observe_window_bounds(window, Self::bounds_changed);
        let activation = cx.observe_window_activation(window, |_, window, cx| {
            status_icon::activation_changed(window, cx);
        });
        Self {
            root,
            memory,
            _bounds: bounds,
            _activation: activation,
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
        // The tiles' rows are not part of the size to open at next time.
        memory
            .unsaved
            .set(Some(gpui::size(size.width, size.height - grown(cx))));
        let unsaved = memory.unsaved.clone();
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
    fn sone_size_parses_w_by_h(#[case] text: &str, #[case] expected: Option<(f32, f32)>) {
        assert_eq!(parse_size(text), expected.map(|(w, h)| size(px(w), px(h))));
    }

    fn options(vars: &[(&str, &str)]) -> Result<Options, OptionsError> {
        Options::from_vars(ShotPolicy::LIVE, |name| {
            vars.iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| OsString::from(value))
        })
    }

    #[rstest]
    #[case::nothing(&[], true)]
    #[case::sized(&[("SONE_SIZE", "300x480")], false)]
    #[case::trace_only(&[("SONE_TRACE", "1")], true)]
    #[cfg_attr(feature = "shot", case::shot(&[("SONE_SHOT", "/tmp/x.png")], false))]
    fn options_remember_only_a_plain_launch(#[case] vars: &[(&str, &str)], #[case] remember: bool) {
        assert_eq!(options(vars).unwrap().remember, remember);
    }

    #[rstest]
    #[case::inside("300x480", Ok(size(px(300.), px(480.))))]
    #[case::outside("400x500", Ok(size(px(380.), px(500.))))]
    #[case::not_a_size("big", Err(OptionsError::Size("big".into())))]
    fn sone_size_is_kept_inside_the_limits(
        #[case] raw: &str,
        #[case] expected: Result<Size<Pixels>, OptionsError>,
    ) {
        let size = options(&[("SONE_SIZE", raw)]).map(|options| options.size.unwrap());
        assert_eq!(size, expected);
    }
}
