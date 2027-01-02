use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use gpui::{
    Context, FocusHandle, IntoElement, Render, Subscription, Task, Window, WindowVisibility,
};
use jiff::tz::TimeZone;
use sone_kit::{
    layout::{MOBILE, tile_extra},
    memory, persist,
    shell::{self, MAX_SIZE},
    status_icon,
    vm::{Intent, Vm},
};
use sone_screens::Screen;
use sone_sonos::{
    Activity, Command, Household, HouseholdState, Overlay, Phase, RoomId, StartError, Update,
};

use crate::{
    dispatch::{Desk, dispatch, on_fault, on_notice},
    here::current_room,
    launch::Timing,
    present::{Now, present},
    ui_state::UiState,
};

pub struct Root {
    focus: FocusHandle,
    #[cfg(target_os = "macos")]
    _indicator: Subscription,
    content: Content,
    #[cfg(target_vendor = "apple")]
    demo: Option<Box<crate::demo::Demo>>,
    timing: Timing,
    drawn: bool,
    quit: Option<Task<()>>,
    settle: Option<Task<()>>,
}

const SETTLE: Duration = Duration::from_secs(3);

enum Content {
    Fixture(Box<Vm>),
    Live(Box<Live>),
}

struct Live {
    household: Option<Household>,
    state: Arc<HouseholdState>,
    overlay: Overlay,
    ui: UiState,
    zone: TimeZone,
    activity: Option<Activity>,
    visible: bool,
    trace: bool,
    trace_ready: Option<Instant>,
    timer: Option<(Instant, Task<()>)>,
    _updates: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

pub type Started = Result<(Household, flume::Receiver<Update>), StartError>;

pub enum Feed {
    Fixture(Box<Vm>),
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
            // A hidden panel may never render. Use the same room as the panel, even in demo mode.
            #[cfg(target_os = "macos")]
            _indicator: cx.observe_self(|root, cx| {
                if let Content::Live(live) = &root.content
                    && !live.visible
                    && status_icon::is_on(cx)
                {
                    status_icon::update(cx, root.vm().current.as_ref());
                }
            }),
            content,
            #[cfg(target_vendor = "apple")]
            demo: None,
            timing,
            drawn: false,
            quit: None,
            settle: None,
        }
    }

    fn vm(&self) -> Vm {
        #[cfg(target_vendor = "apple")]
        if let Some(demo) = &self.demo {
            return demo.vm();
        }
        match &self.content {
            Content::Fixture(vm) => vm.as_ref().clone(),
            Content::Live(live) => present(&live.state, &live.overlay, &live.ui, &live.now()),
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
        let commands = dispatch(
            intent,
            Desk {
                state: &live.state,
                overlay: &mut live.overlay,
                ui: &mut live.ui,
                now: &now,
            },
        );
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

    fn first_frame(&mut self, window: &Window, cx: &Context<Self>) {
        if self.drawn {
            return;
        }
        self.drawn = true;
        if self.timing.trace {
            let started = self.timing.started;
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
        let vm = self.vm();
        #[cfg(target_os = "macos")]
        status_icon::update(cx, vm.current.as_ref());
        #[cfg(target_vendor = "apple")]
        let preview = self.demo.is_some();
        #[cfg(target_os = "ios")]
        let demo_button =
            (preview || vm.phase == sone_kit::vm::Phase::NoneFound).then(|| self.demo_button(cx));
        self.first_frame(window, cx);
        // The window makes room for the tiles' rows, which a phone's screen cannot.
        if !MOBILE {
            let width = window.viewport_size().width.min(MAX_SIZE.width);
            let extra = tile_extra(width, vm.tray.len());
            if shell::grown(cx) != extra {
                window.defer(cx, move |window, cx| shell::grow(window, cx, extra));
            }
        }
        self.settle = Some(cx.spawn(async move |_, cx| {
            cx.background_executor().timer(SETTLE).await;
            memory::return_free_memory();
        }));
        let root = cx.entity();
        let screen = Screen::new(vm, self.focus.clone(), move |intent, _window, cx| {
            root.update(cx, |root, cx| {
                #[cfg(target_vendor = "apple")]
                {
                    // A gesture queued just before leaving the demo must never reach a speaker.
                    if preview != root.demo.is_some() {
                        return;
                    }
                    if let Some(demo) = &mut root.demo {
                        demo.input(intent);
                        cx.notify();
                        return;
                    }
                }
                root.intent(intent, cx);
            });
        });
        #[cfg(target_os = "ios")]
        let screen = screen.with_demo_button(demo_button);
        #[cfg(target_os = "macos")]
        {
            use gpui::{InteractiveElement as _, ParentElement as _, Styled as _, div};
            div()
                .size_full()
                .on_action(cx.listener(|root, _: &crate::ToggleDemo, _, cx| {
                    root.toggle_demo(cx);
                    crate::install_menu(cx, root.demo.is_some());
                }))
                .child(screen)
        }
        #[cfg(not(target_os = "macos"))]
        screen
    }
}

#[cfg(target_vendor = "apple")]
impl Root {
    fn toggle_demo(&mut self, cx: &mut Context<Self>) {
        self.demo = self
            .demo
            .is_none()
            .then(|| Box::new(crate::demo::Demo::new()));
        cx.notify();
    }

    #[cfg(target_os = "ios")]
    fn demo_button(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        use gpui::{
            InteractiveElement as _, ParentElement as _, StatefulInteractiveElement as _,
            Styled as _, div, px,
        };
        use sone_kit::theme::Theme;

        let theme = *cx.global::<Theme>();
        let root = cx.entity();
        let label = if self.demo.is_some() {
            "Exit Demo"
        } else {
            "Try Demo"
        };
        div()
            .id("toggle-demo")
            .flex()
            .h_full()
            .items_center()
            .px(px(16.))
            .text_size(px(14.))
            .text_color(theme.ink)
            .active(move |style| style.text_color(theme.ink_2))
            .child(label)
            .on_click(move |_, _, cx| root.update(cx, Self::toggle_demo))
    }
}

impl Live {
    fn start(household: Started, timing: Timing, window: &mut Window, cx: &Context<Root>) -> Self {
        let remembered = persist::load()
            .and_then(|saved| saved.room)
            .and_then(|raw| match sone_sonos::PlayerId::try_new(raw) {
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
        let root = cx.weak_entity();
        let subscriptions = vec![
            cx.on_system_wake(move |cx| {
                let told = root.update(cx, |root, _| {
                    if let Content::Live(live) = &root.content {
                        live.woke();
                    }
                });
                if told.is_err() {
                    log::debug!("the computer woke after the window closed");
                }
            }),
            // A Wayland compositor says this way that the app draws the title buttons from now on.
            cx.observe_window_appearance(window, |_, _, cx| cx.notify()),
            cx.observe_window_activation(window, |root, window, cx| {
                if let Content::Live(live) = &mut root.content {
                    live.report_activity(window, cx);
                }
                cx.notify();
            }),
            cx.observe_window_visibility(window, |root, visibility, window, cx| {
                if let Content::Live(live) = &mut root.content {
                    live.visible = visibility == WindowVisibility::Visible;
                    live.report_activity(window, cx);
                }
            }),
            cx.on_app_quit(|root, _| {
                if let Content::Live(live) = &mut root.content {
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
            // A window that waits in the menu bar starts out unseen.
            visible: window.visibility().is_visible(),
            trace: timing.trace,
            trace_ready: timing.trace.then_some(timing.started),
            timer: None,
            _updates: updates,
            _subscriptions: subscriptions,
        };
        live.report_activity(window, cx);
        live.arm(cx);
        live
    }

    fn now(&self) -> Now {
        Now {
            instant: Instant::now(),
            zone: self.zone.clone(),
        }
    }

    fn woke(&self) {
        log::info!("the computer woke; checking the household");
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
                    Desk {
                        state: &self.state,
                        overlay: &mut self.overlay,
                        ui: &mut self.ui,
                        now: &now,
                    },
                );
            }
            Update::Notice(notice) => on_notice(&notice, &self.state, &mut self.ui, &now),
        }
        self.arm(cx);
        cx.notify();
    }

    fn settle_selection(&mut self) {
        if self.state.phase != Phase::Ready {
            return;
        }
        let current = current_room(&self.state, &self.ui).map(|room| room.id.clone());
        if current != self.ui.selected {
            self.ui.selected = current;
        }
    }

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

    fn report_activity(&mut self, window: &Window, cx: &Context<Root>) {
        // A visible status item still needs updates if speaker events fall back to polling.
        let activity = if !self.visible && !status_icon::is_on(cx) {
            Activity::Hidden
        } else if self.visible && window.is_window_active() {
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

fn rooms_read(state: &HouseholdState) -> String {
    state
        .rooms
        .iter()
        .map(|room| {
            let volume = room
                .rendering
                .as_ref()
                .map_or_else(|| "?".to_owned(), |r| r.volume.to_string());
            let transport = state
                .group_of(&room.id)
                .and_then(|group| group.transport.as_ref())
                .map_or_else(|| "?".to_owned(), |t| format!("{:?}", t.state));
            format!("{} {volume} {transport}", room.name)
        })
        .collect::<Vec<_>>()
        .join(", ")
}
