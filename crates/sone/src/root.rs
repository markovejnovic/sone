use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use gpui::{
    Context, FocusHandle, IntoElement, Render, Subscription, Task, Window, WindowVisibility,
};
use jiff::tz::TimeZone;
use sone_kit::{
    memory, persist,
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
            content,
            #[cfg(target_vendor = "apple")]
            demo: None,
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
        let live_vm = || match &self.content {
            Content::Fixture(vm) => vm.as_ref().clone(),
            Content::Live(live) => present(&live.state, &live.overlay, &live.ui, &live.now()),
        };
        #[cfg(not(target_vendor = "apple"))]
        let vm = live_vm();
        #[cfg(target_vendor = "apple")]
        let vm = self
            .demo
            .as_deref()
            .map_or_else(live_vm, crate::demo::Demo::vm);
        #[cfg(target_vendor = "apple")]
        let preview = self.demo.is_some();
        #[cfg(target_os = "ios")]
        let footer = self.footer(vm.phase, window, cx);
        self.first_frame(window, cx);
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
        {
            use gpui::{ParentElement as _, Styled as _, div};
            div().relative().size_full().child(screen).child(footer)
        }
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
        #[cfg(not(target_vendor = "apple"))]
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
    fn footer(&self, phase: sone_kit::vm::Phase, window: &Window, cx: &Context<Self>) -> gpui::Div {
        use gpui::{
            InteractiveElement as _, ParentElement as _, StatefulInteractiveElement as _,
            Styled as _, div, px,
        };
        use sone_kit::theme::Theme;

        let theme = *cx.global::<Theme>();
        let item = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .flex()
                .h_full()
                .items_center()
                .px(px(16.))
                .text_size(px(14.))
                .text_color(theme.ink_2)
                .active(|style| style.text_color(theme.ink))
                .child(label)
        };
        let mut row = div()
            .absolute()
            .bottom(window.insets().effective().bottom)
            .w_full()
            .h(sone_screens::FOOTER_HEIGHT)
            .flex()
            .justify_center()
            .items_center();
        let preview = self.demo.is_some();
        if preview || phase == sone_kit::vm::Phase::NoneFound {
            let label = if preview { "Exit Demo" } else { "Try Demo" };
            let root = cx.entity();
            row = row.child(item("toggle-demo", label).text_color(theme.ink).on_click(
                move |_, _, cx| {
                    root.update(cx, Self::toggle_demo);
                },
            ));
        }
        row.child(item("privacy", "Privacy Policy").on_click(|_, _, cx| {
            cx.open_url(crate::PRIVACY_URL);
        }))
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
