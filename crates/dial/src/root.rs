//! The window's root view: the only place that knows both the household and the screen.
//!
//! In fixture mode (`DIAL_STATE`) it draws a named view model and logs every intent; nothing
//! touches the network. In live mode it runs the [`Household`] `main` started, keeps the latest
//! published state, the optimistic [`Overlay`] and the [`UiState`], and on every frame draws
//! [`present`]'s view model of them.
//!
//! Time in live mode, without idle frames:
//! - a foreground task awaits `updates.recv_async()` and applies each [`Update`];
//! - one timer task sleeps until the earliest deadline of the overlay's quiet windows, the
//!   message and typed-volume time-outs, the end of the 400 ms blank and fault flashes.
//!   Replacing the task cancels the previous wait, so nothing wakes when nothing is due.
//!
//! The window's activity sets the polling cadence of a household whose events are blocked:
//! key, visible, hidden ([`Activity`]). When the Mac wakes, the household is told at once
//! ([`Command::Resync`]): the network may have changed under it while it slept.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use dial_kit::{
    mac::{self, WakeObserver},
    memory, persist,
    vm::{Intent, Vm},
};
use dial_screens::Screen;
use dial_sonos::{
    Activity, Command, Household, HouseholdState, Overlay, Phase, RoomId, StartError, Update,
};
use gpui::{
    Context, FocusHandle, IntoElement, Render, Subscription, Task, Window, WindowVisibility,
};
use jiff::tz::TimeZone;

use crate::{
    dispatch::{dispatch, on_fault, on_notice},
    here::current_room,
    launch::Timing,
    present::{Now, present},
    ui_state::UiState,
};

/// The window's root view; see the module docs.
pub struct Root {
    focus: FocusHandle,
    content: Content,
    timing: Timing,
    /// The first frame has been drawn (`DIAL_TRACE`, `DIAL_QUIT_AFTER_MS`).
    drawn: bool,
    /// The `DIAL_QUIT_AFTER_MS` wait, held so it lives as long as the root.
    quit: Option<Task<()>>,
    /// Hands freed memory back once nothing has been drawn for [`SETTLE`]; every frame restarts
    /// it, and replacing it cancels the last.
    settle: Option<Task<()>>,
}

/// How long the window must go undrawn before its freed memory goes back to macOS: past a
/// drag, a page change, a resize or launch, which free what their frames made.
const SETTLE: Duration = Duration::from_secs(3);

enum Content {
    Fixture(Box<Vm>),
    Live(Box<Live>),
}

/// The live household and everything drawn from it.
struct Live {
    /// `None` once the app quits (dropping it unsubscribes), or if it never started.
    household: Option<Household>,
    state: Arc<HouseholdState>,
    overlay: Overlay,
    ui: UiState,
    zone: TimeZone,
    activity: Option<Activity>,
    visible: bool,
    /// `DIAL_TRACE=1`: log the window's activity as it changes, for `tools/measure.py`.
    trace: bool,
    /// When the process started, until the household's first `Ready` logs it (`DIAL_TRACE`).
    trace_ready: Option<Instant>,
    timer: Option<(Instant, Task<()>)>,
    _updates: Option<Task<()>>,
    /// The wake notifications and the task that passes them on.
    _wake: Option<(WakeObserver, Task<()>)>,
    _subscriptions: Vec<Subscription>,
}

/// A household as [`Household::start`] returns it.
pub type Started = Result<(Household, flume::Receiver<Update>), StartError>;

/// Where the window's view models come from.
pub enum Feed {
    Fixture(Box<Vm>),
    /// Started in `main`, so discovery runs while GPUI opens the window.
    Household(Started),
}

impl Root {
    pub fn new(feed: Feed, timing: Timing, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let content = match feed {
            Feed::Fixture(vm) => Content::Fixture(vm),
            Feed::Household(started) => {
                Content::Live(Box::new(Live::start(started, timing, window, cx)))
            }
        };
        Self {
            focus,
            content,
            timing,
            drawn: false,
            quit: None,
            settle: None,
        }
    }

    fn intent(&mut self, intent: Intent, cx: &mut Context<Self>) {
        let live = match &mut self.content {
            Content::Fixture(_) => {
                log::info!("intent: {intent:?}");
                return;
            }
            Content::Live(live) => live,
        };
        let now = live.now();
        let before = live.ui.selected.clone();
        let commands = dispatch(intent, &live.state, &mut live.overlay, &mut live.ui, &now);
        if let Some(household) = &live.household {
            for command in commands {
                household.send(command);
            }
        }
        if live.ui.selected != before
            && let Some(room) = &live.ui.selected
        {
            let room = room.as_str().to_owned();
            persist::update(|saved| saved.room = Some(room));
        }
        live.arm(cx);
        cx.notify();
    }

    /// Logs the first frame once it is drawn, and schedules `DIAL_QUIT_AFTER_MS`, once.
    fn first_frame(&mut self, window: &Window, cx: &Context<Self>) {
        if self.drawn {
            return;
        }
        self.drawn = true;
        if self.timing.trace {
            let started = self.timing.started;
            // Next-frame callbacks run at the next display-link tick, once this frame has been
            // laid out, rasterised, painted and presented.
            window.on_next_frame(move |_, _| {
                log::info!(
                    "first frame after {:.1} ms",
                    started.elapsed().as_secs_f64() * 1e3
                );
            });
        }
        let Some(after) = self.timing.quit_after else {
            return;
        };
        let at = self.timing.started + after;
        self.quit = Some(cx.spawn(async move |_, cx| {
            cx.background_executor()
                .timer(at.saturating_duration_since(Instant::now()))
                .await;
            cx.update(|cx| cx.quit());
        }));
    }
}

impl Render for Root {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let vm = match &self.content {
            Content::Fixture(vm) => vm.as_ref().clone(),
            Content::Live(live) => present(&live.state, &live.overlay, &live.ui, &live.now()),
        };
        self.first_frame(window, cx);
        self.settle = Some(cx.spawn(async move |_, cx| {
            cx.background_executor().timer(SETTLE).await;
            memory::return_free_memory();
        }));
        let root = cx.entity();
        Screen::new(vm, self.focus.clone(), move |intent, _window, cx| {
            root.update(cx, |root, cx| root.intent(intent, cx));
        })
    }
}

impl Live {
    fn start(household: Started, timing: Timing, window: &mut Window, cx: &Context<Root>) -> Self {
        let remembered = persist::load()
            .and_then(|saved| saved.room)
            .and_then(|raw| match dial_sonos::PlayerId::new(raw) {
                Ok(player) => Some(RoomId::new(player)),
                Err(err) => {
                    log::warn!("ignoring the remembered room: {err}");
                    None
                }
            });
        let (household, updates) = match household {
            Ok((household, updates)) => (Some(household), Some(updates)),
            Err(err) => {
                log::error!("could not start the household: {err}");
                (None, None)
            }
        };
        let state = if household.is_some() {
            HouseholdState::discovering()
        } else {
            HouseholdState {
                phase: Phase::NoneFound,
                searching: false,
                ..HouseholdState::discovering()
            }
        };
        let wake = household.is_some().then(|| watch_wake(cx));
        let updates = updates.map(|updates| {
            cx.spawn_in(window, async move |this, cx| {
                while let Ok(update) = updates.recv_async().await {
                    let applied = this.update_in(cx, |root, window, cx| {
                        if let Content::Live(live) = &mut root.content {
                            live.receive(update, window, cx);
                        }
                    });
                    if applied.is_err() {
                        break;
                    }
                }
            })
        });
        let subscriptions = vec![
            cx.observe_window_activation(window, |root, window, cx| {
                if let Content::Live(live) = &mut root.content {
                    live.report_activity(window);
                }
                cx.notify();
            }),
            cx.observe_window_visibility(window, |root, visibility, window, _| {
                if let Content::Live(live) = &mut root.content {
                    live.visible = visibility == WindowVisibility::Visible;
                    live.report_activity(window);
                }
            }),
            cx.on_app_quit(|root, _| {
                if let Content::Live(live) = &mut root.content {
                    // Dropping the household unsubscribes every SID within its 500 ms budget.
                    live.household.take();
                }
                async {}
            }),
        ];
        let mut live = Self {
            household,
            state: Arc::new(state),
            overlay: Overlay::default(),
            ui: UiState::new(remembered, timing.started),
            zone: TimeZone::system(),
            activity: None,
            visible: true,
            trace: timing.trace,
            trace_ready: timing.trace.then_some(timing.started),
            timer: None,
            _updates: updates,
            _wake: wake,
            _subscriptions: subscriptions,
        };
        live.report_activity(window);
        live.arm(cx);
        live
    }

    fn now(&self) -> Now {
        Now {
            instant: Instant::now(),
            zone: self.zone.clone(),
        }
    }

    /// The Mac woke: the household may be on another network, or its subscriptions gone.
    fn woke(&self) {
        log::info!("the Mac woke; checking the household");
        if let Some(household) = &self.household {
            household.send(Command::Resync);
        }
    }

    fn receive(&mut self, update: Update, window: &Window, cx: &mut Context<Root>) {
        let now = self.now();
        match update {
            Update::State(state) => {
                self.state = state;
                self.overlay.expire(&self.state.busy, now.instant);
                self.settle_selection();
                self.prepare_pictures(&now, window, cx);
                self.log_ready();
            }
            Update::Fault {
                control,
                room,
                fault,
            } => {
                log::warn!("{control:?} failed for {}: {fault:?}", room.as_str());
                on_fault(
                    &control,
                    &room,
                    &self.state,
                    &mut self.overlay,
                    &mut self.ui,
                    &now,
                );
            }
            Update::Notice(notice) => on_notice(&notice, &self.state, &mut self.ui, &now),
        }
        self.arm(cx);
        cx.notify();
    }

    /// Pins the shown room once rooms are known, so it does not jump as playback changes.
    fn settle_selection(&mut self) {
        if self.state.phase != Phase::Ready {
            return;
        }
        let current = current_room(&self.state, &self.ui).map(|room| room.id.clone());
        if current != self.ui.selected {
            self.ui.selected = current;
        }
    }

    /// While discovering, as soon as the rooms and their speakers are known: rasterise the
    /// pictures the first `Ready` frame shows, so that frame does not stop to draw them. The
    /// household is `Ready` a few hundred milliseconds later, once the first reads are in.
    fn prepare_pictures(&self, now: &Now, window: &Window, cx: &mut Context<Root>) {
        if self.state.phase != Phase::Discovering || self.state.rooms.is_empty() {
            return;
        }
        let ready = HouseholdState {
            phase: Phase::Ready,
            ..HouseholdState::clone(&self.state)
        };
        Screen::prepare(&present(&ready, &self.overlay, &self.ui, now), window, cx);
    }

    /// Logs the household's first `Ready`, with `DIAL_TRACE`.
    fn log_ready(&mut self) {
        if self.state.phase != Phase::Ready {
            return;
        }
        let Some(started) = self.trace_ready.take() else {
            return;
        };
        log::info!(
            "household ready after {:.0} ms: {} rooms, events {:?}",
            started.elapsed().as_secs_f64() * 1e3,
            self.state.rooms.len(),
            self.state.events,
        );
        log::info!("rooms: {}", rooms_read(&self.state));
    }

    fn report_activity(&mut self, window: &Window) {
        let activity = if !self.visible {
            Activity::Hidden
        } else if window.is_window_active() {
            Activity::Key
        } else {
            Activity::Visible
        };
        if self.activity == Some(activity) {
            return;
        }
        self.activity = Some(activity);
        if self.trace {
            log::info!("window {activity:?}");
        }
        if let Some(household) = &self.household {
            household.send(Command::Activity(activity));
        }
    }

    /// Arms the one timer for the earliest deadline, unless it is already armed for it.
    fn arm(&mut self, cx: &Context<Root>) {
        let now = Instant::now();
        let next = [self.overlay.next_deadline(), self.ui.next_deadline(now)]
            .into_iter()
            .flatten()
            .filter(|at| *at > now)
            .min();
        if next == self.timer.as_ref().map(|(at, _)| *at) {
            return;
        }
        self.timer = next.map(|at| {
            let task = cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(at.saturating_duration_since(Instant::now()))
                    .await;
                this.update(cx, |root, cx| {
                    if let Content::Live(live) = &mut root.content {
                        live.tick(cx);
                    }
                })
                .ok();
            });
            (at, task)
        });
    }

    fn tick(&mut self, cx: &mut Context<Root>) {
        let now = Instant::now();
        self.timer = None;
        self.overlay.expire(&self.state.busy, now);
        self.ui.expire(now);
        self.arm(cx);
        cx.notify();
    }
}

/// Hears the Mac wake, and tells the live household each time.
fn watch_wake(cx: &Context<Root>) -> (WakeObserver, Task<()>) {
    let (woke, wakes) = flume::unbounded();
    // AppKit calls this on the main thread, outside GPUI: only hand the news on.
    let observer = mac::on_wake(move || {
        if woke.send(()).is_err() {
            log::debug!("the Mac woke after the household stopped listening");
        }
    });
    let task = cx.spawn(async move |this, cx| {
        while wakes.recv_async().await.is_ok() {
            let told = this.update(cx, |root, _| {
                if let Content::Live(live) = &root.content {
                    live.woke();
                }
            });
            if told.is_err() {
                break;
            }
        }
    });
    (observer, task)
}

/// Each room's volume and transport as read, for `DIAL_TRACE`: `Kitchen 25 Paused`, with `?` for
/// what has not been read yet.
fn rooms_read(state: &HouseholdState) -> String {
    state
        .rooms
        .iter()
        .map(|room| {
            let volume = room
                .rendering
                .as_ref()
                .map_or_else(|| "?".to_owned(), |r| r.volume.get().to_string());
            let transport = state
                .group_of(&room.id)
                .and_then(|group| group.transport.as_ref())
                .map_or_else(|| "?".to_owned(), |t| format!("{:?}", t.state));
            format!("{} {volume} {transport}", room.name)
        })
        .collect::<Vec<_>>()
        .join(", ")
}
