use gpui::{
    AnyElement, App, Bounds, ElementId, Entity, FontWeight, HitboxBehavior, Hsla,
    InteractiveElement as _, IntoElement, LongPressEvent, MouseButton, ParentElement as _, Pixels,
    SharedString, Size, StatefulInteractiveElement as _, Styled as _, TouchPhase, Window, canvas,
    div, point, px, size,
};
use sone_kit::{
    layout::{GUTTER, MARGIN, MOBILE, Metrics, TILE_STRIP, TRACK_HEIGHT, tile_columns, tile_rows},
    vm::{Gesture, Intent, Link, RoomKey, TrayKey},
};
use sone_ui::{
    icon::Icon,
    key::{Key, Kind},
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
const NAME_SHARE: f32 = 0.92;
const RADIUS: f32 = 12.;
/// How far the slider's input reaches into the tile's sides, past the ruler, for the knob.
const KNOB_ROOM: f32 = if MOBILE { 9. } else { 6. };
const SLIDER_INSET: f32 = 5.;
/// Where the track runs within the strip.
const TRACK_Y: f32 = if MOBILE { 12. } else { 8. };
const LINK: f32 = if MOBILE { 20. } else { 16. };
const LINK_INSET: f32 = 5.;
/// The corner that takes a press meant for the chain, a finger's width on a phone.
const LINK_HIT: f32 = if MOBILE { 44. } else { LINK + LINK_INSET };
/// How far inside a tile's edge the leader's line runs, clear of the selection's.
const LEADER_INSET: f32 = 3.;

/// The rows of room tiles.
struct Grid {
    y: Pixels,
    tile: Size<Pixels>,
    columns: usize,
}

impl Grid {
    fn of(m: &Metrics, y: Pixels, rooms: usize) -> Self {
        let rows = tile_rows(rooms);
        let height = (m.tray - GUTTER * text::count(rows - 1)) / text::count(rows);
        Self {
            y,
            tile: size(m.room_key_width(rooms), height),
            columns: tile_columns(rooms),
        }
    }

    fn cell(&self, i: usize) -> Bounds<Pixels> {
        let (column, row) = (i % self.columns, i / self.columns);
        let x = MARGIN + (self.tile.width + GUTTER) * text::count(column);
        let y = self.y + (self.tile.height + GUTTER) * text::count(row);
        bounds(x, y, self.tile.width, self.tile.height)
    }
}

/// What the pointer is doing among the tiles.
#[derive(Clone, Default)]
struct Pointer {
    over: Option<RoomKey>,
    /// The room whose slider is being dragged.
    turning: Option<RoomKey>,
}

pub fn tray(frame: &Frame, window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
    let rooms = &frame.vm.tray;
    let grid = Grid::of(frame.metrics(), frame.at.tray_y, rooms.len());
    if rooms.is_empty() {
        return (0..GHOSTS)
            .map(|i| place(Key::new(("ghost", i), Kind::Ghost), grid.cell(i)).into_any_element())
            .collect();
    }
    let pointer = window.use_keyed_state("tray-pointer", cx, |_, _| Pointer::default());
    let Pointer { over, turning } = pointer.read(cx).clone();
    // Pointing at any room of a group lights all of it.
    let lit = over.and_then(|over| rooms.iter().find(|room| room.room == over)?.lead.as_ref());
    rooms
        .iter()
        .enumerate()
        .map(|(i, room)| {
            let lit = lit.is_some() && room.lead.as_ref() == lit;
            let turning = turning.as_ref() == Some(&room.room);
            tile(
                frame,
                i,
                room,
                grid.cell(i),
                Look { lit, turning },
                &pointer,
            )
        })
        .collect()
}

#[derive(Clone, Copy)]
struct Look {
    lit: bool,
    turning: bool,
}

fn part(part: &str, room: &RoomKey) -> ElementId {
    ElementId::Name(SharedString::from(format!("{part}:{room}")))
}

fn tile(
    frame: &Frame,
    i: usize,
    room: &TrayKey,
    at: Bounds<Pixels>,
    look: Look,
    pointer: &Entity<Pointer>,
) -> AnyElement {
    let slider = room
        .volume
        .map(|volume| slider(frame, room, volume, at.size.width, pointer));
    let mut tile = place(div(), at)
        .id(part("tile", &room.room))
        .on_hover({
            let (pointer, key) = (pointer.clone(), room.room.clone());
            move |hovered, _, cx| {
                pointer.update(cx, |pointer, cx| {
                    if *hovered {
                        pointer.over = Some(key.clone());
                    } else if pointer.over.as_ref() == Some(&key) {
                        pointer.over = None;
                    }
                    cx.notify();
                });
            }
        })
        .child(room_key(frame, i, room, at.size, look.turning).size_full())
        .children(group_ring(frame, room, look.lit))
        .children(leader_line(frame, room, look.lit))
        .children(room.volume.map(|_| hold_to_mute(frame, room)))
        .children(slider)
        .children(room.link.map(|link| link_corner(frame, room, link)));
    if room.volume.is_some() {
        let mute = frame.emit.press(Intent::ToggleRoomMute(room.room.clone()));
        tile = tile.on_mouse_down(MouseButton::Right, move |_, window, cx| mute(window, cx));
    }
    tile.into_any_element()
}

fn outline(inset: f32, colour: Hsla) -> gpui::Div {
    div()
        .absolute()
        .top(px(inset))
        .left(px(inset))
        .bottom(px(inset))
        .right(px(inset))
        .rounded(px(RADIUS - inset))
        .border_1()
        .border_color(colour)
}

/// Lights every room of the group pointed at. The selected one has its own outline.
fn group_ring(frame: &Frame, room: &TrayKey, lit: bool) -> Option<gpui::Div> {
    (lit && !room.selected).then(|| outline(0., frame.theme.ink_2.opacity(0.8)))
}

/// A faint line inside the tile of the room that leads a group.
fn leader_line(frame: &Frame, room: &TrayKey, lit: bool) -> Option<gpui::Div> {
    let strength = if lit { 1. } else { 0.55 };
    (room.lead.as_ref() == Some(&room.room))
        .then(|| outline(LEADER_INSET, frame.theme.led_on.opacity(strength)))
}

/// A long press on the tile above its slider mutes the room, where a finger has no second button.
fn hold_to_mute(frame: &Frame, room: &TrayKey) -> impl IntoElement {
    let mute = frame.emit.press(Intent::ToggleRoomMute(room.room.clone()));
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |_, hitbox, window, _| {
            window.on_mouse_event(move |event: &LongPressEvent, phase, window, cx| {
                if phase.bubble() && event.phase == TouchPhase::Started && hitbox.is_hovered(window)
                {
                    // This also keeps the tile's tooltip away.
                    window.prevent_default();
                    cx.stop_propagation();
                    mute(window, cx);
                }
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .right_0()
    .bottom(TILE_STRIP)
}

/// The chain that joins a room to the selected one's group, lit while it is in it.
fn link_corner(frame: &Frame, room: &TrayKey, link: Link) -> impl IntoElement {
    let press = {
        let emit = frame.emit.clone();
        let key = room.room.clone();
        move |window: &mut Window, cx: &mut App| {
            // The tile behind would select the room as well.
            cx.stop_propagation();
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
        .absolute()
        .top(px(LINK_INSET))
        .right(px(LINK_INSET))
        .size(px(LINK));
    let corner = div()
        .id(part("link-corner", &room.room))
        .absolute()
        .top_0()
        .right_0()
        .size(px(LINK_HIT))
        .child(mark);
    if link.pending {
        corner
    } else {
        corner.on_click(move |_, window, cx| press(window, cx))
    }
}

fn slider(
    frame: &Frame,
    room: &TrayKey,
    volume: Volume,
    tile: Pixels,
    pointer: &Entity<Pointer>,
) -> gpui::Div {
    let width = tile - px(2. * (SLIDER_INSET + KNOB_ROOM));
    let track = Bounds::new(
        point(px(KNOB_ROOM), px(TRACK_Y)),
        size(width, px(TRACK_HEIGHT)),
    );
    let (emit, key) = (frame.emit.clone(), room.room.clone());
    let (steps, stepped) = (frame.emit.clone(), room.room.clone());
    let pointer = pointer.clone();
    let input = VolumeInput::new(part("tile-volume", &room.room), Some(volume))
        .fill()
        .track(track)
        .on_volume(move |gesture: Gesture<Volume>, window, cx| {
            let turning = match gesture {
                Gesture::Begin => Some(Some(key.clone())),
                Gesture::End => Some(None),
                Gesture::Set(_) => None,
            };
            if let Some(turning) = turning {
                pointer.update(cx, |pointer, cx| {
                    pointer.turning = turning;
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
        .left(px(SLIDER_INSET))
        .bottom(px(3.))
        .w(tile - px(2. * SLIDER_INSET))
        .h(TILE_STRIP)
        .child(
            Ruler::new(part("tile-ruler", &room.room), width, Some(volume))
                .muted(room.muted)
                .compact()
                .absolute()
                .left(px(KNOB_ROOM))
                .top(px(TRACK_Y)),
        )
        .child(input)
}

pub fn pictures(m: &Metrics, rooms: &[TrayKey]) -> Vec<Picture> {
    let grid = Grid::of(m, px(0.), rooms.len());
    rooms
        .iter()
        .map(|room| room_picture(room, grid.tile))
        .collect()
}

fn room_picture(room: &TrayKey, tile: Size<Pixels>) -> Picture {
    // Inside the corner the chain sits in.
    let area = Bounds::new(
        point(px(12.), px(14.)),
        size(tile.width - px(24.), tile.height - px(37.) - TILE_STRIP),
    );
    Picture::fit(
        part("room-picture", &room.room),
        room.art,
        area,
        Some(px(ART_CAP)),
    )
    .state(room.picture)
}

/// The tile itself: its picture and name, which select the room, or with the secondary modifier
/// add it to the group.
fn room_key(frame: &Frame, i: usize, room: &TrayKey, tile: Size<Pixels>, turning: bool) -> Key {
    let theme = &frame.theme;
    let ink = match (room.offline(), room.selected) {
        (true, _) => theme.ink_3,
        (false, true) => theme.ink,
        (false, false) => theme.ink_2,
    };
    let tooltip: SharedString = match i {
        0..9 => format!("{} ({SECONDARY}{})", room.name, i + 1).into(),
        _ => room.name.clone(),
    };
    // While its slider is dragged the name gives way to the number.
    let label = match room.volume {
        Some(volume) if turning => volume.to_string().into(),
        _ => room.name.clone(),
    };
    let emit = frame.emit.clone();
    let key = room.room.clone();
    Key::new(
        part("room", &room.room),
        if room.selected {
            Kind::Selected
        } else {
            Kind::Raised
        },
    )
    .flex_col()
    .justify_end()
    .pb(TILE_STRIP + px(4.))
    .tooltip(tooltip)
    .on_press(move |window, cx| {
        let intent = if window.modifiers().secondary(cx) {
            Intent::ToggleMember(key.clone())
        } else {
            Intent::SelectRoom(key.clone())
        };
        emit.send(intent, window, cx);
    })
    .child(room_picture(room, tile))
    .child(
        div()
            .max_w(tile.width * NAME_SHARE)
            .truncate()
            .text_size(px(11.))
            .line_height(px(13.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(ink)
            .child(label),
    )
}
