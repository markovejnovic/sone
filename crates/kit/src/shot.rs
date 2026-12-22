//! Screenshots without screen capture, for agents and checks (docs/architecture.md section 9).
//!
//! GPUI draws only on display-link ticks, which macOS stops while the window is occluded or the
//! screen is locked; [`force_draw`] draws anyway. With the `shot` feature, `shell::open` runs a
//! `ShotRequest` from the environment: after `DIAL_SHOT_DELAY_MS` it replays `DIAL_POINTER`,
//! forces a draw, renders the scene offscreen (`Window::render_to_image`, no permission needed)
//! to `DIAL_SHOT`, and quits.
//!
//! `DIAL_POINTER` is a `;`-separated list of steps, in window points:
//! `move 160,300; down; up` hovers, presses and releases; `down` and `up` take an optional
//! position and modifiers (`down 40,500 shift`), two presses in a row at one spot are a
//! double-click, and `wait 200` lets 200 ms of animation run before the next step. The pointer
//! starts outside the window, so the real cursor never leaves a hover in a shot. Only an app
//! that set [`ShotPolicy::FIXTURE`] replays it; any other refuses the shot.

use std::time::Duration;

use gpui::{App, Global, Modifiers, Pixels, Point, Window, point, px};

/// Draws the window now, as the display link would. Needed whenever it is not visible.
pub fn force_draw(window: &mut Window, cx: &mut App) {
    window.refresh();
    let arena = window.draw(cx);
    arena.clear(cx);
}

/// How `shell::open` treats a `DIAL_SHOT` request; live unless the app sets one.
///
/// Set it as a global before opening the window. Without one the shell uses the default,
/// [`ShotPolicy::LIVE`], so a binary that never reaches real speakers opts in to
/// [`ShotPolicy::FIXTURE`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShotPolicy {
    /// The wait before the shot when `DIAL_SHOT_DELAY_MS` is unset.
    pub default_delay: Duration,
    pub pointer: PointerPolicy,
}

/// Whether `DIAL_POINTER` may send synthetic input to the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PointerPolicy {
    Allow,
    /// Live speakers: a `DIAL_POINTER` request fails the shot instead of pressing keys.
    Refuse,
}

impl ShotPolicy {
    /// Fixtures and examples: the frame is ready at once and input touches nothing real. Set it
    /// only where no speaker is reachable.
    pub const FIXTURE: Self = Self {
        default_delay: Duration::from_millis(300),
        pointer: PointerPolicy::Allow,
    };
    /// The live household: give discovery time, and never send input to real speakers.
    pub const LIVE: Self = Self {
        default_delay: Duration::from_secs(3),
        pointer: PointerPolicy::Refuse,
    };
}

impl Default for ShotPolicy {
    /// [`Self::LIVE`]: a binary that forgets to choose fails a pointer shot instead of pressing
    /// real keys.
    fn default() -> Self {
        Self::LIVE
    }
}

impl Global for ShotPolicy {}

/// One step of a `DIAL_POINTER` script.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PointerStep {
    /// Moves the pointer, dragging if a button is down.
    Move(Point<Pixels>),
    /// Presses the left button, at the current position unless one is given.
    Down(Option<Point<Pixels>>, Modifiers),
    /// Releases the left button.
    Up(Option<Point<Pixels>>, Modifiers),
    /// Lets time pass so animations run.
    Wait(Duration),
}

/// Errors returned by [`parse_pointer`].
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum PointerParseError {
    #[error(
        "unknown pointer step {0:?}; expected move X,Y | down [X,Y] [shift alt cmd ctrl] | up .. | wait MS"
    )]
    UnknownStep(String),
    #[error("pointer step {step:?} has no valid X,Y position")]
    BadPosition { step: String },
    #[error("pointer step {step:?} has an unknown modifier {modifier:?}")]
    BadModifier { step: String, modifier: String },
    #[error("pointer step {step:?} needs a whole number of milliseconds")]
    BadWait { step: String },
}

/// Parses a `DIAL_POINTER` script (see the module docs).
///
/// # Errors
///
/// A step is unknown or malformed; the error names it.
pub fn parse_pointer(script: &str) -> Result<Vec<PointerStep>, PointerParseError> {
    script
        .split(';')
        .map(str::trim)
        .filter(|step| !step.is_empty())
        .map(parse_step)
        .collect()
}

fn parse_step(step: &str) -> Result<PointerStep, PointerParseError> {
    let mut words = step.split_whitespace();
    let verb = words.next().unwrap_or_default();
    let rest: Vec<&str> = words.collect();
    match verb {
        "move" => {
            let [at] = rest.as_slice() else {
                return Err(PointerParseError::BadPosition { step: step.into() });
            };
            position(at)
                .map(PointerStep::Move)
                .ok_or_else(|| PointerParseError::BadPosition { step: step.into() })
        }
        "down" | "up" => {
            let (at, modifiers) = press(step, &rest)?;
            Ok(if verb == "down" {
                PointerStep::Down(at, modifiers)
            } else {
                PointerStep::Up(at, modifiers)
            })
        }
        "wait" => match rest.as_slice() {
            [ms] => ms
                .parse()
                .map(|ms| PointerStep::Wait(Duration::from_millis(ms)))
                .map_err(|_| PointerParseError::BadWait { step: step.into() }),
            _ => Err(PointerParseError::BadWait { step: step.into() }),
        },
        _ => Err(PointerParseError::UnknownStep(step.into())),
    }
}

/// The optional position and the modifiers of a `down` or `up` step.
fn press(
    step: &str,
    words: &[&str],
) -> Result<(Option<Point<Pixels>>, Modifiers), PointerParseError> {
    let (at, names) = match words.split_first() {
        Some((first, names)) if first.contains(',') => (
            Some(
                position(first)
                    .ok_or_else(|| PointerParseError::BadPosition { step: step.into() })?,
            ),
            names,
        ),
        _ => (None, words),
    };
    let modifiers = names
        .iter()
        .try_fold(Modifiers::default(), |modifiers, name| match *name {
            "shift" => Ok(Modifiers {
                shift: true,
                ..modifiers
            }),
            "alt" => Ok(Modifiers {
                alt: true,
                ..modifiers
            }),
            "cmd" => Ok(Modifiers {
                platform: true,
                ..modifiers
            }),
            "ctrl" => Ok(Modifiers {
                control: true,
                ..modifiers
            }),
            other => Err(PointerParseError::BadModifier {
                step: step.into(),
                modifier: other.into(),
            }),
        })?;
    Ok((at, modifiers))
}

/// `160,300` as a point; finite numbers only.
fn position(text: &str) -> Option<Point<Pixels>> {
    let (x, y) = text.split_once(',')?;
    let (x, y): (f32, f32) = (x.trim().parse().ok()?, y.trim().parse().ok()?);
    (x.is_finite() && y.is_finite()).then(|| point(px(x), px(y)))
}

#[cfg(feature = "shot")]
pub use capture::{CaptureError, ShotEnvError, ShotRequest, capture};

#[cfg(feature = "shot")]
mod capture {
    use std::{
        error::Error,
        path::{Path, PathBuf},
        time::{Duration, Instant},
    };

    use gpui::{
        App, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels,
        PlatformInput, Point, Window, point, px,
    };

    use super::{
        PointerParseError, PointerPolicy, PointerStep, ShotPolicy, force_draw, parse_pointer,
    };

    /// A `DIAL_SHOT` request, read from the environment once.
    #[derive(Clone, Debug, PartialEq)]
    pub struct ShotRequest {
        pub path: PathBuf,
        pub delay: Duration,
        pub pointer: Vec<PointerStep>,
        /// `DIAL_TRACE`: log the forced draw's time.
        pub trace: bool,
    }

    /// Errors returned by [`ShotRequest::from_env`].
    #[derive(Debug, thiserror::Error)]
    pub enum ShotEnvError {
        #[error("DIAL_SHOT_DELAY_MS={0:?} is not a whole number of milliseconds")]
        Delay(String),
        #[error("DIAL_POINTER: {0}")]
        Pointer(#[from] PointerParseError),
        #[error(
            "DIAL_POINTER is refused: synthetic input never goes to live speakers, and a window \
             is live unless its binary sets ShotPolicy::FIXTURE"
        )]
        PointerRefused,
    }

    /// Errors returned by [`capture`].
    #[derive(Debug, thiserror::Error)]
    pub enum CaptureError {
        #[error("failed to render the window offscreen: {0}")]
        Render(#[source] Box<dyn Error + Send + Sync>),
        #[error("failed to write {}: {source}", path.display())]
        Save {
            path: PathBuf,
            source: Box<dyn Error + Send + Sync>,
        },
    }

    impl ShotRequest {
        /// Reads `DIAL_SHOT`, `DIAL_SHOT_DELAY_MS` and `DIAL_POINTER`; `Ok(None)` when
        /// `DIAL_SHOT` is unset. `trace` is the window's `DIAL_TRACE`.
        ///
        /// # Errors
        ///
        /// The delay or the pointer script is malformed, or `policy` refuses a pointer script.
        pub fn from_env(policy: ShotPolicy, trace: bool) -> Result<Option<Self>, ShotEnvError> {
            let Some(path) = std::env::var_os("DIAL_SHOT") else {
                return Ok(None);
            };
            let delay = match std::env::var("DIAL_SHOT_DELAY_MS") {
                Ok(ms) => {
                    Duration::from_millis(ms.trim().parse().map_err(|_| ShotEnvError::Delay(ms))?)
                }
                Err(_) => policy.default_delay,
            };
            let pointer = match std::env::var("DIAL_POINTER") {
                Ok(script) => match policy.pointer {
                    PointerPolicy::Allow => parse_pointer(&script)?,
                    PointerPolicy::Refuse => return Err(ShotEnvError::PointerRefused),
                },
                Err(_) => Vec::new(),
            };
            Ok(Some(Self {
                path: path.into(),
                delay,
                pointer,
                trace,
            }))
        }

        /// After the delay: replays the pointer script, captures the window and quits.
        pub fn schedule(self, window: &Window, cx: &App) {
            let executor = cx.background_executor().clone();
            window
                .spawn(cx, async move |cx| {
                    executor.timer(self.delay).await;
                    let mut pointer = Pointer::default();
                    // The real cursor may rest over the window; a shot shows only scripted input.
                    let park = PointerStep::Move(Pointer::PARKED);
                    for &step in std::iter::once(&park).chain(&self.pointer) {
                        if let PointerStep::Wait(delay) = step {
                            executor.timer(delay).await;
                            continue;
                        }
                        cx.update(|window, cx| pointer.apply(step, window, cx)).ok();
                    }
                    cx.update(|window, cx| {
                        if let Err(err) = self.capture(window, cx) {
                            log::error!("{err}");
                        }
                        cx.quit();
                    })
                    .ok();
                })
                .detach();
        }

        fn capture(&self, window: &mut Window, cx: &mut App) -> Result<(), CaptureError> {
            let started = Instant::now();
            force_draw(window, cx);
            let drawn = started.elapsed();
            if self.trace {
                log::info!("forced draw took {:.2} ms", drawn.as_secs_f64() * 1e3);
            }
            capture(window, cx, &self.path)?;
            log::info!("shot {}", self.path.display());
            Ok(())
        }
    }

    /// Draws the window and saves what it shows, at device resolution, as a PNG.
    ///
    /// # Errors
    ///
    /// The offscreen render or the write failed.
    pub fn capture(window: &mut Window, cx: &mut App, path: &Path) -> Result<(), CaptureError> {
        force_draw(window, cx);
        let image = window
            .render_to_image()
            .map_err(|err| CaptureError::Render(err.into()))?;
        image.save(path).map_err(|source| CaptureError::Save {
            path: path.to_path_buf(),
            source: source.into(),
        })
    }

    /// Where the synthetic pointer is and what it holds.
    #[derive(Debug)]
    struct Pointer {
        at: Point<Pixels>,
        down: bool,
        /// Where the last press was and how many presses in a row landed there.
        clicks: Option<(Point<Pixels>, usize)>,
    }

    impl Default for Pointer {
        fn default() -> Self {
            Self {
                at: Self::PARKED,
                down: false,
                clicks: None,
            }
        }
    }

    impl Pointer {
        /// Outside the window, where nothing is hovered.
        const PARKED: Point<Pixels> = point(px(-1.), px(-1.));

        /// Sends one step's event. Hit testing uses the last drawn frame, so draw before and after.
        fn apply(&mut self, step: PointerStep, window: &mut Window, cx: &mut App) {
            force_draw(window, cx);
            let event = match step {
                PointerStep::Move(at) => {
                    self.at = at;
                    self.clicks = self.clicks.filter(|(spot, _)| *spot == at);
                    PlatformInput::MouseMove(MouseMoveEvent {
                        position: at,
                        pressed_button: self.down.then_some(MouseButton::Left),
                        modifiers: Modifiers::default(),
                    })
                }
                PointerStep::Down(at, modifiers) => {
                    self.at = at.unwrap_or(self.at);
                    let count = match self.clicks {
                        Some((spot, count)) if spot == self.at => count + 1,
                        Some(_) | None => 1,
                    };
                    self.clicks = Some((self.at, count));
                    self.down = true;
                    PlatformInput::MouseDown(MouseDownEvent {
                        button: MouseButton::Left,
                        position: self.at,
                        modifiers,
                        click_count: count,
                        first_mouse: false,
                    })
                }
                PointerStep::Up(at, modifiers) => {
                    self.at = at.unwrap_or(self.at);
                    self.down = false;
                    PlatformInput::MouseUp(MouseUpEvent {
                        button: MouseButton::Left,
                        position: self.at,
                        modifiers,
                        click_count: self.clicks.map_or(1, |(_, count)| count),
                    })
                }
                PointerStep::Wait(_) => return,
            };
            window.dispatch_event(event, cx);
            force_draw(window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    fn at(x: f32, y: f32) -> Point<Pixels> {
        point(px(x), px(y))
    }

    /// A binary that sets no policy may be driving real speakers, so its pointer scripts fail.
    #[test]
    fn a_window_without_a_policy_refuses_synthetic_input() {
        assert_eq!(ShotPolicy::default().pointer, PointerPolicy::Refuse);
    }

    #[test]
    fn press_and_release_script_parses_in_order() {
        assert_eq!(
            parse_pointer("move 160,300; down; up").unwrap(),
            vec![
                PointerStep::Move(at(160., 300.)),
                PointerStep::Down(None, Modifiers::default()),
                PointerStep::Up(None, Modifiers::default()),
            ]
        );
    }

    #[test]
    fn press_takes_a_position_and_modifiers() {
        assert_eq!(
            parse_pointer(" down 40.5,500 shift alt ;wait 200;; up 80,500").unwrap(),
            vec![
                PointerStep::Down(
                    Some(at(40.5, 500.)),
                    Modifiers {
                        shift: true,
                        alt: true,
                        ..Modifiers::default()
                    }
                ),
                PointerStep::Wait(Duration::from_millis(200)),
                PointerStep::Up(Some(at(80., 500.)), Modifiers::default()),
            ]
        );
    }

    #[rstest]
    #[case::unknown_verb("click 1,2", PointerParseError::UnknownStep("click 1,2".into()))]
    #[case::move_without_position("move", PointerParseError::BadPosition { step: "move".into() })]
    #[case::not_a_number("move a,b", PointerParseError::BadPosition { step: "move a,b".into() })]
    #[case::not_finite("move NaN,3", PointerParseError::BadPosition { step: "move NaN,3".into() })]
    #[case::bad_modifier("down hyper", PointerParseError::BadModifier { step: "down hyper".into(), modifier: "hyper".into() })]
    #[case::bad_wait("wait soon", PointerParseError::BadWait { step: "wait soon".into() })]
    fn malformed_step_is_named(#[case] script: &str, #[case] expected: PointerParseError) {
        assert_eq!(parse_pointer(script), Err(expected));
    }
}
