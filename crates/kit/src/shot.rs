use std::{ffi::OsString, num::ParseIntError, path::PathBuf, str::FromStr as _, time::Duration};

use gpui::{App, Modifiers, Pixels, Point, Window, point, px};
use strum::EnumString;

pub fn force_draw(window: &mut Window, cx: &mut App) {
    window.refresh();
    let arena = window.draw(cx);
    arena.clear(cx);
}

/// How a screenshot is taken of a window, live or drawn from a fixture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShotPolicy {
    pub default_delay: Duration,
    pub pointer: PointerPolicy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PointerPolicy {
    Allow,
    Refuse,
}

impl ShotPolicy {
    pub const FIXTURE: Self = Self {
        default_delay: Duration::from_millis(300),
        pointer: PointerPolicy::Allow,
    };
    pub const LIVE: Self = Self {
        default_delay: Duration::from_secs(3),
        pointer: PointerPolicy::Refuse,
    };
}

/// A screenshot asked for with `SONE_SHOT`.
#[derive(Clone, Debug, PartialEq)]
pub struct ShotRequest {
    pub path: PathBuf,
    pub delay: Duration,
    pub pointer: Vec<PointerStep>,
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum ShotEnvError {
    #[error("SONE_SHOT needs a build with `--features shot`")]
    Unsupported,
    #[error("SONE_SHOT_DELAY_MS={raw:?} is not a whole number of milliseconds: {source}")]
    Delay { raw: String, source: ParseIntError },
    #[error("SONE_POINTER: {0}")]
    Pointer(#[from] PointerParseError),
    #[error("SONE_POINTER is refused: synthetic input never goes to live speakers")]
    PointerRefused,
}

impl ShotRequest {
    pub fn from_vars(
        policy: ShotPolicy,
        lookup: impl Fn(&str) -> Option<OsString>,
    ) -> Result<Option<Self>, ShotEnvError> {
        let Some(path) = lookup("SONE_SHOT") else {
            return Ok(None);
        };
        if cfg!(not(feature = "shot")) {
            return Err(ShotEnvError::Unsupported);
        }
        let var = |name| lookup(name).and_then(|value| value.into_string().ok());
        let delay = match var("SONE_SHOT_DELAY_MS") {
            None => policy.default_delay,
            Some(raw) => match raw.trim().parse() {
                Ok(ms) => Duration::from_millis(ms),
                Err(source) => return Err(ShotEnvError::Delay { raw, source }),
            },
        };
        let pointer = match (var("SONE_POINTER"), policy.pointer) {
            (None, _) => Vec::new(),
            (Some(script), PointerPolicy::Allow) => parse_pointer(&script)?,
            (Some(_), PointerPolicy::Refuse) => return Err(ShotEnvError::PointerRefused),
        };
        Ok(Some(Self {
            path: path.into(),
            delay,
            pointer,
        }))
    }
}

/// A press or release of the left button, where the pointer already is unless `at` says.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Press {
    pub at: Option<Point<Pixels>>,
    pub modifiers: Modifiers,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PointerStep {
    Move(Point<Pixels>),
    Down(Press),
    Up(Press),
    Wait(Duration),
}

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

pub fn parse_pointer(script: &str) -> Result<Vec<PointerStep>, PointerParseError> {
    script
        .split(';')
        .map(str::trim)
        .filter(|step| !step.is_empty())
        .map(parse_step)
        .collect()
}

#[derive(Clone, Copy, Debug, EnumString)]
#[strum(serialize_all = "lowercase")]
enum Verb {
    Move,
    Down,
    Up,
    Wait,
}

#[derive(Clone, Copy, Debug, EnumString)]
#[strum(serialize_all = "lowercase")]
enum Held {
    Shift,
    Alt,
    Cmd,
    Ctrl,
}

impl Held {
    const fn hold(self, modifiers: &mut Modifiers) {
        match self {
            Self::Shift => modifiers.shift = true,
            Self::Alt => modifiers.alt = true,
            Self::Cmd => modifiers.platform = true,
            Self::Ctrl => modifiers.control = true,
        }
    }
}

fn parse_step(step: &str) -> Result<PointerStep, PointerParseError> {
    let (verb, words) = step.split_once(char::is_whitespace).unwrap_or((step, ""));
    let verb = Verb::from_str(verb).map_err(|_| PointerParseError::UnknownStep(step.into()))?;
    match verb {
        Verb::Move => position(words)
            .map(PointerStep::Move)
            .ok_or_else(|| PointerParseError::BadPosition { step: step.into() }),
        Verb::Down => press(step, words).map(PointerStep::Down),
        Verb::Up => press(step, words).map(PointerStep::Up),
        Verb::Wait => words
            .trim()
            .parse()
            .map(|ms| PointerStep::Wait(Duration::from_millis(ms)))
            .map_err(|_| PointerParseError::BadWait { step: step.into() }),
    }
}

fn press(step: &str, words: &str) -> Result<Press, PointerParseError> {
    let mut press = Press::default();
    for (i, word) in words.split_whitespace().enumerate() {
        if i == 0 && word.contains(',') {
            let at = position(word)
                .ok_or_else(|| PointerParseError::BadPosition { step: step.into() })?;
            press.at = Some(at);
            continue;
        }
        Held::from_str(word)
            .map_err(|_| PointerParseError::BadModifier {
                step: step.into(),
                modifier: word.into(),
            })?
            .hold(&mut press.modifiers);
    }
    Ok(press)
}

fn position(text: &str) -> Option<Point<Pixels>> {
    let (x, y) = text.split_once(',')?;
    let (x, y): (f32, f32) = (x.trim().parse().ok()?, y.trim().parse().ok()?);
    (x.is_finite() && y.is_finite()).then(|| point(px(x), px(y)))
}

#[cfg(feature = "shot")]
pub use capture::{CaptureError, capture};

#[cfg(feature = "shot")]
mod capture {
    use std::{
        error::Error,
        path::{Path, PathBuf},
        time::Instant,
    };

    use gpui::{
        App, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels,
        PlatformInput, Point, Window, point, px,
    };

    use super::{PointerStep, Press, ShotRequest, force_draw};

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
        /// Plays the pointer script, saves the picture, then quits the app.
        pub(crate) fn schedule(self, trace: bool, window: &Window, cx: &App) {
            let executor = cx.background_executor().clone();
            window
                .spawn(cx, async move |cx| {
                    executor.timer(self.delay).await;
                    let mut pointer = Pointer::default();
                    let park = PointerStep::Move(Pointer::PARKED);
                    for &step in std::iter::once(&park).chain(&self.pointer) {
                        if let PointerStep::Wait(delay) = step {
                            executor.timer(delay).await;
                            continue;
                        }
                        cx.update(|window, cx| pointer.apply(step, window, cx)).ok();
                    }
                    cx.update(|window, cx| {
                        if let Err(err) = self.capture(trace, window, cx) {
                            log::error!("{err}");
                        }
                        cx.quit();
                    })
                    .ok();
                })
                .detach();
        }

        fn capture(
            &self,
            trace: bool,
            window: &mut Window,
            cx: &mut App,
        ) -> Result<(), CaptureError> {
            let started = Instant::now();
            force_draw(window, cx);
            let drawn = started.elapsed();
            if trace {
                log::info!("forced draw took {:.2} ms", drawn.as_secs_f64() * 1e3);
            }
            capture(window, cx, &self.path)?;
            log::info!("shot {}", self.path.display());
            Ok(())
        }
    }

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

    #[derive(Debug)]
    struct Pointer {
        at: Point<Pixels>,
        down: bool,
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
        const PARKED: Point<Pixels> = point(px(-1.), px(-1.));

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
                PointerStep::Down(Press { at, modifiers }) => {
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
                PointerStep::Up(Press { at, modifiers }) => {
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

    fn request(
        policy: ShotPolicy,
        vars: &[(&str, &str)],
    ) -> Result<Option<ShotRequest>, ShotEnvError> {
        ShotRequest::from_vars(policy, |name| {
            vars.iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| value.into())
        })
    }

    #[rstest]
    fn no_shot_is_taken_unless_asked_for() {
        assert_eq!(request(ShotPolicy::LIVE, &[]), Ok(None));
    }

    #[cfg(feature = "shot")]
    #[rstest]
    fn live_window_refuses_synthetic_input() {
        let vars = [("SONE_SHOT", "/tmp/x.png"), ("SONE_POINTER", "move 1,2")];
        assert_eq!(
            request(ShotPolicy::LIVE, &vars),
            Err(ShotEnvError::PointerRefused)
        );
        assert!(request(ShotPolicy::FIXTURE, &vars).is_ok());
    }

    #[cfg(not(feature = "shot"))]
    #[rstest]
    fn shot_without_the_feature_is_refused() {
        assert_eq!(
            request(ShotPolicy::FIXTURE, &[("SONE_SHOT", "/tmp/x.png")]),
            Err(ShotEnvError::Unsupported)
        );
    }

    #[rstest]
    fn press_and_release_script_parses_in_order() {
        assert_eq!(
            parse_pointer("move 160,300; down; up").unwrap(),
            vec![
                PointerStep::Move(at(160., 300.)),
                PointerStep::Down(Press::default()),
                PointerStep::Up(Press::default()),
            ]
        );
    }

    #[rstest]
    fn press_takes_a_position_and_modifiers() {
        assert_eq!(
            parse_pointer(" down 40.5,500 shift alt ;wait 200;; up 80,500").unwrap(),
            vec![
                PointerStep::Down(Press {
                    at: Some(at(40.5, 500.)),
                    modifiers: Modifiers {
                        shift: true,
                        alt: true,
                        ..Modifiers::default()
                    }
                }),
                PointerStep::Wait(Duration::from_millis(200)),
                PointerStep::Up(Press {
                    at: Some(at(80., 500.)),
                    ..Press::default()
                }),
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
