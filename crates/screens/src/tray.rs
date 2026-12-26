//! The rooms, under the display. The selected room's group stands in a card, one row each with its
//! own volume; every other room is a button below, and rooms playing together share one.

use std::{fmt::Write as _, time::Duration};

use gpui::{
    AnyElement, App, Background, Bounds, ElementId, Entity, FontWeight, HitboxBehavior,
    InteractiveElement as _, IntoElement, LongPressEvent, MouseButton, ParentElement as _, Pixels,
    SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, TouchPhase, Window,
    canvas, div, point, px, size,
};
use sone_kit::{
    layout::{
        GROUP_ROW, GUTTER, MARGIN, MOBILE, Metrics, ROOM_CHIP, TILE_STRIP, TRACK_HEIGHT,
        tile_columns,
    },
    vm::{Gesture, Intent, Link, RoomKey, TrayKey},
};
use sone_ui::{
    icon::Icon,
    key::{Key, Kind, gradient},
    legend::tnum,
    motion,
    picture::Picture,
    ruler::{Ruler, VolumeInput},
};
use sone_units::Volume;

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
const ART_CAP: f32 = 128.;
const RADIUS: f32 = 12.;
/// How long a room takes to get to a new place.
const MOVE: Duration = Duration::from_millis(220);
/// The picture at the start of a row.
const ROW_ART: f32 = 36.;
/// Where a row's name starts, and how much of the row's width it has.
const ROW_NAME_X: f32 = 48.;
const ROW_NAME_SHARE: f32 = 0.27;
/// How far a slider's input reaches past its ruler, for the knob.
const KNOB_ROOM: f32 = if MOBILE { 9. } else { 6. };
/// Where the track runs within the slider's strip.
const TRACK_Y: f32 = if MOBILE { 12. } else { 8. };
const LINK: f32 = if MOBILE { 20. } else { 16. };
const LINK_INSET: f32 = 5.;
/// The corner that takes a press meant for the chain, a finger's width on a phone.
const LINK_HIT: f32 = if MOBILE {
    44.
} else {
    LINK + LINK_INSET + LINK_INSET
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Form {
    /// In the card of the selected group.
    Row,
    /// A button outside it.
    Chip,
}

struct Item<'a> {
    room: &'a TrayKey,
    /// How far into the tray the room is, from `0`.
    index: usize,
    at: Bounds<Pixels>,
    form: Form,
    /// Whether the room's plate starts and ends here: down the card, or along its button.
    first: bool,
    last: bool,
}

/// Rooms by how far into the tray they are.
type Rooms<'a> = Vec<(usize, &'a TrayKey)>;

/// The rooms of the card, then the others with each group's side by side.
fn split(rooms: &[TrayKey]) -> (Rooms<'_>, Rooms<'_>) {
    let linked = |room: &TrayKey| room.link.is_some_and(|link| link.on);
    let joined = rooms.iter().any(|room| !room.selected && linked(room));
    let (card, others): (Vec<_>, Vec<_>) = rooms
        .iter()
        .enumerate()
        .partition(|(_, room)| joined && (room.selected || linked(room)));
    let mut shelf = Rooms::with_capacity(others.len());
    for (i, room) in &others {
        if shelf.iter().any(|(placed, _)| placed == i) {
            continue;
        }
        match &room.group {
            Some(group) => shelf.extend(
                others
                    .iter()
                    .filter(|(_, other)| other.group.as_ref() == Some(group)),
            ),
            None => shelf.push((*i, room)),
        }
    }
    (card, shelf)
}

/// Where each room goes in the tray, which starts `y` down the window. The card's rows and the
/// buttons below it stretch to fill the tray together.
fn arrange<'a>(m: &Metrics, y: Pixels, rooms: &'a [TrayKey]) -> Vec<Item<'a>> {
    let (card, shelf) = split(rooms);
    let columns = tile_columns(shelf.len());
    let rows = shelf.len().div_ceil(columns);
    let between = usize::from(!card.is_empty() && rows > 0) + rows.saturating_sub(1);
    let natural = GROUP_ROW * text::count(card.len()) + ROOM_CHIP * text::count(rows);
    let stretch = (m.tray - GUTTER * text::count(between)) / natural;
    let (row_h, chip_h) = (GROUP_ROW * stretch, ROOM_CHIP * stretch);

    let width = m.window.width - MARGIN * 2.;
    let last = card.len().saturating_sub(1);
    let mut items: Vec<Item<'a>> = card
        .iter()
        .enumerate()
        .map(|(row, &(index, room))| Item {
            room,
            index,
            at: bounds(MARGIN, y + row_h * text::count(row), width, row_h),
            form: Form::Row,
            first: row == 0,
            last: row == last,
        })
        .collect();
    let top = if card.is_empty() {
        y
    } else {
        y + row_h * text::count(card.len()) + GUTTER
    };
    let unit = (width - GUTTER * text::count(columns - 1)) / text::count(columns);
    let together = |a: usize, b: usize| {
        a / columns == b / columns
            && shelf
                .get(b)
                .is_some_and(|(_, other)| other.group.is_some() && other.group == shelf[a].1.group)
    };
    items.extend(shelf.iter().enumerate().map(|(i, &(index, room))| {
        let joins_next = together(i, i + 1);
        let x = MARGIN + (unit + GUTTER) * text::count(i % columns);
        let y = top + (chip_h + GUTTER) * text::count(i / columns);
        let w = if joins_next { unit + GUTTER } else { unit };
        Item {
            room,
            index,
            at: bounds(x, y, w, chip_h),
            form: Form::Chip,
            first: i == 0 || !together(i - 1, i),
            last: !joins_next,
        }
    }));
    items
}

/// What changes when rooms change places, as opposed to the window changing size.
fn arrangement(items: &[Item]) -> SharedString {
    let mut stamp = String::new();
    for item in items {
        let form = match item.form {
            Form::Row => 'r',
            Form::Chip if item.first => 'c',
            Form::Chip => 'j',
        };
        let _ = write!(stamp, "{}{form};", item.room.room);
    }
    stamp.into()
}

pub fn tray(frame: &Frame, window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
    let rooms = &frame.vm.tray;
    let m = frame.metrics();
    let y = frame.at.tray_y;
    if rooms.is_empty() {
        let w =
            (m.window.width - MARGIN * 2. - GUTTER * text::count(GHOSTS - 1)) / text::count(GHOSTS);
        return (0..GHOSTS)
            .map(|i| {
                let x = MARGIN + (w + GUTTER) * text::count(i);
                place(Key::new(("ghost", i), Kind::Ghost), bounds(x, y, w, m.tray))
                    .into_any_element()
            })
            .collect();
    }
    // The room whose slider is being dragged.
    let turning = window.use_keyed_state("tray-turning", cx, |_, _| None::<RoomKey>);
    let items = arrange(m, y, rooms);
    let stamp = arrangement(&items);
    // The card is painted last, so that a row on its way in or out passes over the buttons.
    let (rows, chips): (Vec<_>, Vec<_>) = items.iter().partition(|item| item.form == Form::Row);
    chips
        .into_iter()
        .chain(rows)
        .map(|item| room_item(frame, item, &stamp, &turning, window, cx))
        .collect()
}

fn part(part: &str, room: &RoomKey) -> ElementId {
    ElementId::Name(SharedString::from(format!("{part}:{room}")))
}

fn room_item(
    frame: &Frame,
    item: &Item,
    stamp: &SharedString,
    turning: &Entity<Option<RoomKey>>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let room = item.room;
    let id = |name: &str| part(name, &room.room);
    let at = motion::glide(id("place"), stamp, item.at, MOVE, window, cx);
    // A room that turns from a button into a row, or back, fades into its new self on the way.
    let form = motion::watch(id("form"), item.form == Form::Row, window, cx);
    let shown = motion::ease_out(form.progress(MOVE, window, cx));
    let turned = turning.read(cx).as_ref() == Some(&room.room);
    let content = div().absolute().top_0().left_0().size_full().opacity(shown);
    let content = match item.form {
        Form::Row => row(frame, content, item, turned, turning),
        Form::Chip => chip(frame, content, item),
    };
    let mut tile = place(div(), at)
        .id(id("room-item"))
        .overflow_hidden()
        .child(plate(frame, item))
        .child(content);
    if room.volume.is_some() {
        let mute = frame.emit.press(Intent::ToggleRoomMute(room.room.clone()));
        tile = tile.on_mouse_down(MouseButton::Right, move |_, window, cx| mute(window, cx));
    }
    tile.into_any_element()
}

/// What a room stands on, which shows the pointer over it and a press on it. Neighbouring rooms'
/// plates meet, so that a group reads as one thing.
fn plate(frame: &Frame, item: &Item) -> Stateful<gpui::Div> {
    let theme = frame.theme;
    // The selected room, or its group, is the one raised thing in the tray.
    let raised = item.form == Form::Row || item.room.selected;
    let corner = |outer: bool| if outer { px(RADIUS) } else { px(0.) };
    // Solid, so that one room passing another hides it.
    let flat = move |tint| Background::from(theme.shell_bot.blend(tint));
    let (rest, over, down) = if raised {
        (
            gradient(theme.key_top, theme.key_bot),
            gradient(theme.key_hover_top, theme.key_hover_bot),
            gradient(theme.key_down_top, theme.key_down_bot),
        )
    } else {
        (
            flat(theme.plate),
            flat(theme.glyph_hover),
            flat(theme.glyph_down),
        )
    };
    let plate = div()
        .id(part("plate", &item.room.room))
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .bg(rest)
        .hover(move |style| style.bg(over))
        .active(move |style| style.bg(down))
        .border_color(if raised { theme.sel } else { theme.ink_4 });
    let join = div().absolute().bg(theme.ink_4);
    let (first, last) = (item.first, item.last);
    match item.form {
        Form::Row => {
            let plate = plate
                .rounded_t(corner(first))
                .rounded_b(corner(last))
                .border_l_1()
                .border_r_1();
            let plate = if last { plate.border_b_1() } else { plate };
            if first {
                plate.border_t_1()
            } else {
                plate.child(join.top_0().left_0().right_0().h(px(1.)))
            }
        }
        Form::Chip => {
            let plate = plate
                .rounded_l(corner(first))
                .rounded_r(corner(last))
                .border_t_1()
                .border_b_1();
            let plate = if last { plate.border_r_1() } else { plate };
            if first {
                plate.border_l_1()
            } else {
                plate.child(join.top_0().bottom_0().left_0().w(px(1.)))
            }
        }
    }
}

/// The key that selects a room, or with the secondary modifier moves it in or out of the card.
fn select_key(frame: &Frame, item: &Item) -> Key {
    let room = item.room;
    let tooltip: SharedString = match item.index {
        0..9 => format!("{} ({SECONDARY}{})", room.name, item.index + 1).into(),
        _ => room.name.clone(),
    };
    let emit = frame.emit.clone();
    let key = room.room.clone();
    Key::new(part("room", &room.room), Kind::Bare)
        .tooltip(tooltip)
        .on_press(move |window, cx| {
            let intent = if window.modifiers().secondary(cx) {
                Intent::ToggleMember(key.clone())
            } else {
                Intent::SelectRoom(key.clone())
            };
            emit.send(intent, window, cx);
        })
        .size_full()
}

fn ink(frame: &Frame, room: &TrayKey) -> gpui::Hsla {
    match (room.offline(), room.selected) {
        (true, _) => frame.theme.ink_3,
        (false, true) => frame.theme.ink,
        (false, false) => frame.theme.ink_2,
    }
}

fn label(frame: &Frame, room: &TrayKey, text: SharedString) -> gpui::Div {
    div()
        .truncate()
        .text_size(px(11.))
        .line_height(px(13.))
        .font_weight(FontWeight::SEMIBOLD)
        .font_features(tnum())
        .text_color(ink(frame, room))
        .child(text)
}

fn row(
    frame: &Frame,
    content: gpui::Div,
    item: &Item,
    turned: bool,
    turning: &Entity<Option<RoomKey>>,
) -> gpui::Div {
    let room = item.room;
    let size = item.at.size;
    let name_w = size.width * ROW_NAME_SHARE;
    // While its slider is dragged the name gives way to the number.
    let name = match room.volume {
        Some(volume) if turned => volume.to_string().into(),
        _ => room.name.clone(),
    };
    let slider_x = px(ROW_NAME_X) + name_w;
    let slider_w = size.width - slider_x - px(LINK_HIT);
    content
        .child(
            select_key(frame, item)
                .child(picture(room, row_art(size.height)))
                .child(
                    label(frame, room, name)
                        .absolute()
                        .left(px(ROW_NAME_X))
                        .top((size.height - px(13.)) / 2.)
                        .w(name_w - px(4.)),
                ),
        )
        .children(room.volume.map(|_| hold_to_mute(frame, room, slider_x)))
        .children(room.volume.map(|volume| {
            slider(frame, room, volume, slider_w, turning)
                .left(slider_x)
                .top((size.height - TILE_STRIP) / 2.)
        }))
        .children(
            room.link
                .map(|link| link_corner(frame, room, link, (size.height - px(LINK)) / 2.)),
        )
}

fn chip(frame: &Frame, content: gpui::Div, item: &Item) -> gpui::Div {
    let room = item.room;
    content
        .child(
            select_key(frame, item)
                .flex_col()
                .justify_end()
                .pb(px(5.))
                .child(picture(room, chip_art(item.at.size)))
                .child(label(frame, room, room.name.clone()).max_w(item.at.size.width - px(6.))),
        )
        .children(
            room.volume
                .map(|_| hold_to_mute(frame, room, item.at.size.width)),
        )
        .children(
            room.link
                .map(|link| link_corner(frame, room, link, px(LINK_INSET))),
        )
}

/// A long press mutes the room, where a finger has no second button. It reaches `width` in from
/// the left, short of the slider.
fn hold_to_mute(frame: &Frame, room: &TrayKey, width: Pixels) -> impl IntoElement {
    let mute = frame.emit.press(Intent::ToggleRoomMute(room.room.clone()));
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |_, hitbox, window, _| {
            window.on_mouse_event(move |event: &LongPressEvent, phase, window, cx| {
                if phase.bubble() && event.phase == TouchPhase::Started && hitbox.is_hovered(window)
                {
                    // This also keeps the tooltip away.
                    window.prevent_default();
                    cx.stop_propagation();
                    mute(window, cx);
                }
            });
        },
    )
    .absolute()
    .top_0()
    .bottom_0()
    .left_0()
    .w(width)
}

/// The chain that moves a room into the selected room's card, lit while it is in it.
fn link_corner(frame: &Frame, room: &TrayKey, link: Link, top: Pixels) -> impl IntoElement {
    let press = {
        let emit = frame.emit.clone();
        let key = room.room.clone();
        move |window: &mut Window, cx: &mut App| {
            emit.send(Intent::ToggleMember(key.clone()), window, cx);
        }
    };
    let mark = Key::new(part("link", &room.room), Kind::Latch { on: link.on })
        .icon(Icon::Link)
        .icon_size(px(LINK - 3.))
        .disabled(link.pending)
        .tooltip(if link.on {
            "Take out of the group"
        } else {
            "Add to the group"
        })
        .on_press(press.clone())
        .size(px(LINK));
    // The corner is a larger target around the mark. The mark blocks it where they overlap, or
    // both would answer one click.
    let mark = div()
        .occlude()
        .absolute()
        .top(px(LINK_INSET))
        .right(px(LINK_INSET))
        .child(mark);
    let name = room.name.clone();
    let corner = div()
        .id(part("link-corner", &room.room))
        .debug_selector(move || format!("link-{name}"))
        // The room's plate and key are behind: a press that reached them would select the room,
        // and leave it looking held down once it had moved.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .absolute()
        .top(top - px(LINK_INSET))
        .right_0()
        .size(px(LINK_HIT))
        .child(mark);
    if link.pending {
        corner
    } else {
        corner.on_click(move |_, window, cx| press(window, cx))
    }
}

/// A room's volume, `width` wide with the room its knob needs.
fn slider(
    frame: &Frame,
    room: &TrayKey,
    volume: Volume,
    width: Pixels,
    turning: &Entity<Option<RoomKey>>,
) -> gpui::Div {
    let ruler = width - px(2. * KNOB_ROOM);
    let track = Bounds::new(
        point(px(KNOB_ROOM), px(TRACK_Y)),
        size(ruler, px(TRACK_HEIGHT)),
    );
    let (emit, key) = (frame.emit.clone(), room.room.clone());
    let (steps, stepped) = (frame.emit.clone(), room.room.clone());
    let turning = turning.clone();
    let input = VolumeInput::new(part("tile-volume", &room.room), Some(volume))
        .fill()
        .track(track)
        .on_volume(move |gesture: Gesture<Volume>, window, cx| {
            let held = match gesture {
                Gesture::Begin => Some(Some(key.clone())),
                Gesture::End => Some(None),
                Gesture::Set(_) => None,
            };
            if let Some(held) = held {
                turning.update(cx, |turning, cx| {
                    *turning = held;
                    cx.notify();
                });
            }
            emit.send(Intent::RoomVolume(key.clone(), gesture), window, cx);
        })
        .on_step(move |by, window, cx| {
            steps.send(Intent::RoomVolumeStep(stepped.clone(), by), window, cx);
        });
    div()
        .absolute()
        .w(width)
        .h(TILE_STRIP)
        .child(
            Ruler::new(part("tile-ruler", &room.room), ruler, Some(volume))
                .muted(room.muted)
                .compact()
                .absolute()
                .left(px(KNOB_ROOM))
                .top(px(TRACK_Y)),
        )
        .child(input)
}

fn row_art(height: Pixels) -> Bounds<Pixels> {
    Bounds::new(point(px(6.), px(4.)), size(px(ROW_ART), height - px(8.)))
}

/// Under the chain and over the name.
fn chip_art(chip: gpui::Size<Pixels>) -> Bounds<Pixels> {
    Bounds::new(
        point(px(8.), px(6.)),
        size(chip.width - px(16.), chip.height - px(26.)),
    )
}

fn picture(room: &TrayKey, area: Bounds<Pixels>) -> Picture {
    Picture::fit(
        part("room-picture", &room.room),
        room.art,
        area,
        Some(px(ART_CAP)),
    )
    .state(room.picture)
}

pub fn pictures(m: &Metrics, rooms: &[TrayKey]) -> Vec<Picture> {
    arrange(m, px(0.), rooms)
        .iter()
        .map(|item| {
            let area = match item.form {
                Form::Row => row_art(item.at.size.height),
                Form::Chip => chip_art(item.at.size),
            };
            picture(item.room, area)
        })
        .collect()
}
