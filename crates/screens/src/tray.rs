use gpui::{
    AnyElement, App, Bounds, ElementId, Entity, FontWeight, InteractiveElement as _, IntoElement,
    MouseButton, ParentElement as _, Pixels, SharedString, Size, StatefulInteractiveElement as _,
    Styled as _, Window, div, point, px, size,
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
        .children(ring(frame, room, look.lit))
        .children(slider)
        .children(room.link.map(|link| link_key(frame, room, link)));
    if room.volume.is_some() {
        let mute = frame.emit.press(Intent::ToggleRoomMute(room.room.clone()));
        tile = tile.on_mouse_down(MouseButton::Right, move |_, window, cx| mute(window, cx));
    }
    tile.into_any_element()
}

/// The outline of a tile: faint around the room that leads a group, and clear around every room
/// of the group pointed at.
fn ring(frame: &Frame, room: &TrayKey, lit: bool) -> Option<gpui::Div> {
    let leads = room.lead.as_ref() == Some(&room.room);
    let colour = match (lit, leads) {
        (false, false) => return None,
        (false, true) => frame.theme.led_on.opacity(0.45),
        (true, true) => frame.theme.led_on,
        (true, false) => frame.theme.ink_2.opacity(0.8),
    };
    Some(
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .rounded(px(RADIUS))
            .border_1()
            .border_color(colour),
    )
}

/// The chain that joins a room to the selected one's group, whole while it is in it.
fn link_key(frame: &Frame, room: &TrayKey, link: Link) -> Key {
    let emit = frame.emit.clone();
    let key = room.room.clone();
    Key::new(part("link", &room.room), Kind::Latch { on: link.on })
        .icon(if link.on { Icon::Link } else { Icon::Unlink })
        .icon_size(px(LINK - 3.))
        .disabled(link.pending)
        .tooltip(if link.on {
            "Take out of the group"
        } else {
            "Add to the group"
        })
        .on_press(move |window, cx| {
            // The tile behind would select the room as well.
            cx.stop_propagation();
            emit.send(Intent::ToggleMember(key.clone()), window, cx);
        })
        .absolute()
        .top(px(5.))
        .right(px(5.))
        .size(px(LINK))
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
    let area = Bounds::new(
        point(px(9.), px(9.)),
        size(tile.width - px(18.), tile.height - px(32.) - TILE_STRIP),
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
