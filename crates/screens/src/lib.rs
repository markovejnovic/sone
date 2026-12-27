mod bindings;
mod display;
mod frame;
mod keypad;
mod pages;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod settings;
mod text;
mod title;
mod tray;

use std::{rc::Rc, time::Duration};

use gpui::{
    AnyElement, App, Bounds, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _,
    Pixels, RenderOnce, Styled as _, Subscription, Window, div, point, size,
};
use sone_kit::{
    layout::{MOBILE, TitleButtons, metrics},
    shell::MAX_SIZE,
    status_icon,
    theme::Theme,
    vm::{Intent, Page, Phase, Vm},
};
use sone_ui::{key::gradient, motion};

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub use bindings::Settings;
pub use bindings::{KEY_CONTEXT, Quit, SearchAgain, bind_keys};

use crate::{
    bindings::Intends,
    frame::{Emit, Frame, OnIntent, arrange, place},
};

const PAGE_FADE: Duration = Duration::from_millis(120);

#[cfg(target_os = "ios")]
pub const FOOTER_HEIGHT: Pixels = gpui::px(44.);

#[derive(derive_more::Debug, IntoElement)]
pub struct Screen {
    vm: Vm,
    #[debug(skip)]
    focus: FocusHandle,
    #[debug(skip)]
    on_intent: OnIntent,
}

impl Screen {
    #[must_use]
    pub fn new(
        vm: Vm,
        focus: FocusHandle,
        on_intent: impl Fn(Intent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            vm,
            focus,
            on_intent: Rc::new(on_intent),
        }
    }
}

impl Screen {
    pub fn prepare(vm: &Vm, window: &Window, cx: &mut App) {
        let at = arrange(metrics(content(window).size), vm);
        let display = vm
            .current
            .as_ref()
            .filter(|_| vm.phase == Phase::Ready && at.page.is_none())
            .map(|current| display::current_picture(at.metrics.dw, at.display, current));
        for picture in display
            .into_iter()
            .chain(tray::pictures(&at.metrics, &vm.tray))
        {
            picture.prepare(window, cx);
        }
    }
}

impl RenderOnce for Screen {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let at = arrange(metrics(content(window).size), &self.vm);
        let emit = Emit::new(self.on_intent);
        let fade =
            motion::watch("page-fade", self.vm.page, window, cx).progress(PAGE_FADE, window, cx);
        let in_menu_bar = status_icon::is_on(cx);
        let frame = Frame {
            vm: &self.vm,
            theme,
            at,
            emit: emit.clone(),
            // By a status icon the window has no title buttons to clear.
            buttons: if in_menu_bar {
                TitleButtons::Outside
            } else {
                title::buttons(window)
            },
        };
        keep_focus(&self.focus, window, cx);
        let area = content(window);
        let root = div()
            .track_focus(&self.focus)
            .key_context(bindings::context(in_menu_bar))
            .relative()
            .size_full()
            .overflow_hidden()
            .font_family(text::FAMILY)
            .bg(gradient(theme.shell_top, theme.shell_bot))
            .on_action(|_: &bindings::FocusNext, window, cx| window.focus_next(cx))
            .on_action(|_: &bindings::FocusPrevious, window, cx| window.focus_prev(cx))
            .on_action(|_: &bindings::CloseWindow, window, cx| status_icon::close(window, cx));
        let title::Drawn {
            buttons: title_buttons,
            edges,
        } = title::drawn(frame.buttons, window.viewport_size());
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        let (root, gear) = {
            let state = settings::state(window, cx);
            let toggle = state.clone();
            let root =
                root.on_action(move |_: &bindings::Settings, _, cx| settings::toggle(&toggle, cx));
            if *state.read(cx) {
                let card = settings::card(&frame, &state, window, cx);
                let search = state.clone();
                return root
                    .on_action(move |_: &bindings::Back, _, cx| settings::toggle(&state, cx))
                    .on_action(move |_: &bindings::SearchAgain, window, cx| {
                        settings::toggle(&search, cx);
                        emit.send(Intent::SearchAgain, window, cx);
                    })
                    .child(place(div(), area).child(card).children(title_buttons))
                    .children(edges);
            }
            (root, settings::gear(&frame, &state, cx))
        };
        let mut children: Vec<AnyElement> = vec![
            title::strip(&frame).into_any_element(),
            display::display(&frame, window).into_any_element(),
        ];
        children.extend(tray::tray(&frame, window, cx));
        children.extend(keypad::transport_row(&frame, at.transport_y));
        if let (Some(open), Some(current)) = (at.page, frame.current()) {
            children.push(pages::page(&frame, current, open.page, &open.layout, fade));
        }
        if let (Some(layout), Some(current)) = (at.inline_sound, frame.current()) {
            children.push(pages::page(&frame, current, Page::Sound, &layout, 1.));
        }
        let entry = frame
            .current()
            .is_some_and(|current| current.volume.entry.is_some());
        children.extend(title_buttons);
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        children.push(gear.into_any_element());
        let root = root.on_action({
            let emit = emit.clone();
            move |_: &bindings::CommitEntry, window, cx| {
                if entry {
                    emit.send(Intent::CommitEntry, window, cx);
                } else {
                    cx.propagate();
                }
            }
        });
        #[cfg(target_os = "android")]
        let root = {
            let at_home = !entry && at.page.is_none();
            let emit = emit.clone();
            root.on_back_gesture(move |event, window, cx| {
                if event.phase == gpui::BackGesturePhase::Committed {
                    if at_home {
                        cx.quit();
                    } else {
                        emit.send(Intent::Back, window, cx);
                    }
                }
            })
        };
        intents(root, &emit)
            .child(place(div(), area).children(children))
            .children(edges)
    }
}

/// Where the controls go: all of a phone's screen, and the middle of a window that Windows or
/// Linux has made larger than `MAX_SIZE`, which only macOS refuses to do.
fn content(window: &Window) -> Bounds<Pixels> {
    let inset = window.insets().effective();
    let viewport = window.viewport_size();
    #[cfg(target_os = "ios")]
    let viewport = size(viewport.width, viewport.height - FOOTER_HEIGHT);
    let room = size(
        viewport.width - inset.left - inset.right,
        viewport.height - inset.top - inset.bottom,
    );
    let size = if MOBILE { room } else { room.min(&MAX_SIZE) };
    Bounds::new(
        point(
            inset.left + (room.width - size.width) / 2.,
            inset.top + (room.height - size.height) / 2.,
        ),
        size,
    )
}

struct FocusKeeper {
    root: FocusHandle,
    _lost: Subscription,
}

fn keep_focus(root: &FocusHandle, window: &mut Window, cx: &mut App) {
    let keeper = window.use_keyed_state("focus-keeper", cx, |window, cx| FocusKeeper {
        root: root.clone(),
        _lost: cx.on_focus_lost(window, |keeper: &mut FocusKeeper, window, cx| {
            window.focus(&keeper.root, cx);
        }),
    });
    if keeper.read(cx).root != *root {
        keeper.update(cx, |keeper, _| keeper.root = root.clone());
    }
}

fn intents(root: gpui::Div, emit: &Emit) -> gpui::Div {
    fn on<A: gpui::Action + Intends>(root: gpui::Div, emit: &Emit) -> gpui::Div {
        let emit = emit.clone();
        root.on_action(move |action: &A, window, cx| emit.send(action.intent(), window, cx))
    }
    let root = on::<bindings::PlayPause>(root, emit);
    let root = on::<bindings::PauseAll>(root, emit);
    let root = on::<bindings::VolumeUp>(root, emit);
    let root = on::<bindings::VolumeDown>(root, emit);
    let root = on::<bindings::VolumeUpMore>(root, emit);
    let root = on::<bindings::VolumeDownMore>(root, emit);
    let root = on::<bindings::ToggleMute>(root, emit);
    let root = on::<bindings::PreviousTrack>(root, emit);
    let root = on::<bindings::NextTrack>(root, emit);
    let root = on::<bindings::PreviousRoom>(root, emit);
    let root = on::<bindings::NextRoom>(root, emit);
    let root = on::<bindings::ToggleSoundPage>(root, emit);
    let root = on::<bindings::Back>(root, emit);
    let root = on::<bindings::DeleteDigit>(root, emit);
    let root = on::<bindings::TypeDigit>(root, emit);
    let root = on::<bindings::SearchAgain>(root, emit);
    on::<bindings::RoomAt>(root, emit)
}
