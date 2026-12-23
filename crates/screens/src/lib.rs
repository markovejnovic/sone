mod bindings;
mod display;
mod frame;
mod keypad;
mod pages;
mod text;
mod title;
mod tray;

use std::{fmt, rc::Rc, time::Duration};

use dial_kit::{
    layout::metrics,
    theme::Theme,
    vm::{Intent, Page, Phase, Vm},
};
use dial_ui::{key::gradient, motion};
use gpui::{
    AnyElement, App, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    Point, RenderOnce, Size, Styled as _, Subscription, Window, div, point, size,
};

pub use bindings::{KEY_CONTEXT, Quit, SearchAgain, bind_keys};

use crate::{
    bindings::Intends,
    frame::{Emit, Frame, OnIntent, arrange},
};

const PAGE_FADE: Duration = Duration::from_millis(120);

#[derive(IntoElement)]
pub struct Screen {
    vm: Vm,
    focus: FocusHandle,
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
        let at = arrange(metrics(content(window).1), vm);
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

impl fmt::Debug for Screen {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Screen")
            .field("vm", &self.vm)
            .finish_non_exhaustive()
    }
}

impl RenderOnce for Screen {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let at = arrange(metrics(content(window).1), &self.vm);
        let emit = Emit::new(self.on_intent);
        let fade =
            motion::watch("page-fade", self.vm.page, window, cx).progress(PAGE_FADE, window, cx);
        let frame = Frame {
            vm: &self.vm,
            theme,
            m: at.metrics,
            at,
            emit: emit.clone(),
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
            .is_some_and(|current| current.level.entry.is_some());
        keep_focus(&self.focus, window, cx);
        let root = div()
            .track_focus(&self.focus)
            .key_context(KEY_CONTEXT)
            .relative()
            .size_full()
            .overflow_hidden()
            .font_family(text::FAMILY)
            .bg(gradient(theme.shell_top, theme.shell_bot))
            .on_action(|_: &bindings::FocusNext, window, cx| window.focus_next(cx))
            .on_action(|_: &bindings::FocusPrevious, window, cx| window.focus_prev(cx))
            .on_action(|_: &bindings::CloseWindow, window, _| window.remove_window())
            .on_action({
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
        let (origin, area) = content(window);
        intents(root, &emit).child(
            div()
                .absolute()
                .left(origin.x)
                .top(origin.y)
                .w(area.width)
                .h(area.height)
                .children(children),
        )
    }
}

fn content(window: &Window) -> (Point<Pixels>, Size<Pixels>) {
    let inset = window.insets().effective();
    let viewport = window.viewport_size();
    (
        point(inset.left, inset.top),
        size(
            viewport.width - inset.left - inset.right,
            viewport.height - inset.top - inset.bottom,
        ),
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
    on::<bindings::RoomNumber>(root, emit)
}
