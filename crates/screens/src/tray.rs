//! The tray of room keys (design.md 5.4) and the group bracket printed under it.
//!
//! Each key shows the room's picture and name. The picture says what the room does, as the
//! display's does: a glow under it while its group plays, stepped back while it does not, grey
//! while it does not answer. The selected room carries the `sel` ring, and a click selects the room. Past four rooms the keys keep 64 pt
//! and the tray scrolls sideways, bringing the selected key into view whenever the selection
//! changes. Before any room is known the tray shows three empty outlines.

use dial_kit::{
    layout::{GUTTER, MARGIN, Metrics, TRAY_GAP},
    vm::{Intent, TrayKey},
};
use dial_ui::{
    key::{Key, Kind},
    picture::Picture,
    print::TrayBracket,
};
use gpui::{
    AnyElement, App, Bounds, ElementId, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, ScrollHandle, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div, point, px, size,
};

use crate::{
    frame::{Frame, place},
    text,
};

/// Outlines that stand in for rooms while discovery runs.
const GHOSTS: usize = 3;
/// Rooms that share the width; more scroll.
const FITTING: usize = 4;
/// The picture's square is capped, so a wide key does not get a giant speaker.
const ART_CAP: f32 = 128.;
/// The name may take this share of the key's width before it ellipsises.
const NAME_SHARE: f32 = 0.92;
/// Room above a scrolling tray for the keys' highlight and below for their drop shadows.
const SHADOW_ROOM: f32 = 6.;

/// The tray and its bracket, in window coordinates.
pub fn tray(frame: &Frame, window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
    let rooms = &frame.vm.tray;
    let (y, h) = (frame.at.tray_y, frame.m.tray);
    if rooms.is_empty() {
        let w = frame.m.room_key_width(GHOSTS);
        return (0..GHOSTS)
            .map(|i| {
                let x = MARGIN + (w + GUTTER) * text::count(i);
                place(Key::new(("ghost", i), Kind::Ghost), x, y, w, h).into_any_element()
            })
            .collect();
    }
    let w = frame.m.room_key_width(rooms.len());
    let keys = rooms
        .iter()
        .enumerate()
        .map(|(i, room)| room_key(frame, i, room, w, h));
    if rooms.len() <= FITTING {
        let mut out: Vec<AnyElement> = keys
            .enumerate()
            .map(|(i, key)| {
                let x = MARGIN + (w + GUTTER) * text::count(i);
                place(key, x, y, w, h).into_any_element()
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
        .w(frame.m.window.width)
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

/// The scrolling tray's handle; it scrolls the selected key into view when the selection moves.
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

/// The bracket under the current room's group, for keys `w` wide starting at `left`.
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

/// The picture of each room key in a tray of `rooms`, keys sized as [`tray`] sizes them.
pub fn pictures(m: &Metrics, rooms: &[TrayKey]) -> Vec<Picture> {
    let w = m.room_key_width(rooms.len());
    rooms
        .iter()
        .map(|room| room_picture(room, w, m.tray))
        .collect()
}

/// A room key's picture, in a key `w` by `h`.
fn room_picture(room: &TrayKey, w: Pixels, h: Pixels) -> Picture {
    let id = ElementId::Name(SharedString::from(format!("room-picture:{}", room.room.0)));
    let area = Bounds::new(point(px(9.), px(9.)), size(w - px(18.), h - px(32.)));
    Picture::fit(id, room.art, area, Some(px(ART_CAP))).state(room.picture)
}

fn room_key(frame: &Frame, i: usize, room: &TrayKey, w: Pixels, h: Pixels) -> Key {
    let theme = &frame.theme;
    let id = |part: &str| ElementId::Name(SharedString::from(format!("{part}:{}", room.room.0)));
    let picture = room_picture(room, w, h);
    let ink = match (room.offline, room.selected) {
        (true, _) => theme.ink_3,
        (false, true) => theme.ink,
        (false, false) => theme.ink_2,
    };
    let tooltip: SharedString = match i {
        0..9 => format!("{} (⌘{})", room.name, i + 1).into(),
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
