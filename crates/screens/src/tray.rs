use gpui::{
    AnyElement, App, Bounds, ElementId, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, ScrollHandle, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div, point, px, size,
};
use sone_kit::{
    layout::{GUTTER, MARGIN, Metrics, TRAY_GAP},
    vm::{Intent, TrayKey},
};
use sone_ui::{
    key::{Key, Kind},
    picture::Picture,
    print::TrayBracket,
};

use crate::{
    frame::{Frame, bounds, place},
    text,
};

const SECONDARY: &str = if cfg!(target_vendor = "apple") {
    "⌘"
} else {
    "Ctrl+"
};
const GHOSTS: usize = 3;
const FITTING: usize = 4;
const ART_CAP: f32 = 128.;
const NAME_SHARE: f32 = 0.92;
const SHADOW_ROOM: f32 = 6.;

pub fn tray(frame: &Frame, window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
    let rooms = &frame.vm.tray;
    let (y, h) = (frame.at.tray_y, frame.metrics().tray);
    if rooms.is_empty() {
        let w = frame.metrics().room_key_width(GHOSTS);
        return (0..GHOSTS)
            .map(|i| {
                let x = MARGIN + (w + GUTTER) * text::count(i);
                place(Key::new(("ghost", i), Kind::Ghost), bounds(x, y, w, h)).into_any_element()
            })
            .collect();
    }
    let w = frame.metrics().room_key_width(rooms.len());
    let keys = rooms
        .iter()
        .enumerate()
        .map(|(i, room)| room_key(frame, i, room, w, h));
    if rooms.len() <= FITTING {
        let mut out: Vec<AnyElement> = keys
            .enumerate()
            .map(|(i, key)| {
                let x = MARGIN + (w + GUTTER) * text::count(i);
                place(key, bounds(x, y, w, h)).into_any_element()
            })
            .collect();
        out.extend(bracket(frame, MARGIN, w, y + h).map(IntoElement::into_any_element));
        return out;
    }
    let handle = scroll_handle(frame, window, cx);
    let shadow_room = px(SHADOW_ROOM);
    let scroller = div()
        .id("tray")
        .absolute()
        .left_0()
        .top(y - shadow_room)
        .w(frame.metrics().window.width)
        .h(shadow_room + h + TRAY_GAP)
        .overflow_x_scroll()
        .track_scroll(&handle)
        .flex()
        .flex_row()
        .gap(GUTTER)
        .px(MARGIN)
        .pt(shadow_room)
        .children(keys.map(|key| key.flex_none().w(w).h(h)))
        .children(bracket(frame, MARGIN, w, shadow_room + h));
    vec![scroller.into_any_element()]
}

fn scroll_handle(frame: &Frame, window: &mut Window, cx: &mut App) -> ScrollHandle {
    #[derive(Default)]
    struct TrayScroll {
        handle: ScrollHandle,
        selected: Option<usize>,
    }
    let selected = frame.vm.tray.iter().position(|room| room.selected);
    let state = window.use_keyed_state("tray-scroll", cx, |_, _| TrayScroll::default());
    state.update(cx, |state, _| {
        if state.selected != selected {
            state.selected = selected;
            if let Some(i) = selected {
                state.handle.scroll_to_item(i);
            }
        }
        state.handle.clone()
    })
}

fn bracket(frame: &Frame, left: Pixels, w: Pixels, tray_bottom: Pixels) -> Option<TrayBracket> {
    let range = frame.vm.bracket.as_ref()?;
    if range.is_empty() || range.end > frame.vm.tray.len() {
        return None;
    }
    let x = |i: usize| left + (w + GUTTER) * text::count(i);
    Some(TrayBracket::new(
        x(range.start),
        x(range.end - 1) + w,
        tray_bottom,
    ))
}

pub fn pictures(m: &Metrics, rooms: &[TrayKey]) -> Vec<Picture> {
    let w = m.room_key_width(rooms.len());
    rooms
        .iter()
        .map(|room| room_picture(room, w, m.tray))
        .collect()
}

fn room_picture(room: &TrayKey, w: Pixels, h: Pixels) -> Picture {
    let id = ElementId::Name(SharedString::from(format!("room-picture:{}", room.room)));
    let area = Bounds::new(point(px(9.), px(9.)), size(w - px(18.), h - px(32.)));
    Picture::fit(id, room.art, area, Some(px(ART_CAP))).state(room.picture)
}

fn room_key(frame: &Frame, i: usize, room: &TrayKey, w: Pixels, h: Pixels) -> Key {
    let theme = &frame.theme;
    let id = |part: &str| ElementId::Name(SharedString::from(format!("{part}:{}", room.room)));
    let picture = room_picture(room, w, h);
    let ink = match (room.offline(), room.selected) {
        (true, _) => theme.ink_3,
        (false, true) => theme.ink,
        (false, false) => theme.ink_2,
    };
    let tooltip: SharedString = match i {
        0..9 => format!("{} ({SECONDARY}{})", room.name, i + 1).into(),
        _ => room.name.clone(),
    };
    Key::new(
        id("room"),
        if room.selected {
            Kind::Selected
        } else {
            Kind::Raised
        },
    )
    .flex_col()
    .justify_end()
    .pb(px(8.))
    .tooltip(tooltip)
    .on_press(frame.emit.press(Intent::SelectRoom(room.room.clone())))
    .child(picture)
    .child(
        div()
            .max_w(w * NAME_SHARE)
            .truncate()
            .text_size(px(11.))
            .line_height(px(13.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(ink)
            .child(room.name.clone()),
    )
}
