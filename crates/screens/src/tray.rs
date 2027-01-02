//! Each room keeps its card and its own controls when it joins its neighbours.
pub mod drag;
mod magnet;

use std::{fmt::Write as _, time::Duration};

use gpui::{
    AnyElement, App, Bounds, ElementId, Entity, FontWeight, HitboxBehavior,
    InteractiveElement as _, IntoElement, LongPressEvent, MouseButton, ParentElement as _, Pixels,
    SharedString, StatefulInteractiveElement as _, Styled as _, TouchPhase, Window, canvas,
    deferred, div, pattern_slash, point, prelude::FluentBuilder as _, px, size,
};
use sone_kit::{
    layout::{GUTTER, MARGIN, MOBILE, Metrics, ROOM_GRIP, TILE_STRIP, TRACK_HEIGHT, tile_columns},
    vm::{Gesture, Intent, RoomKey, TrayKey},
};
use sone_ui::{
    icon::{Icon, icon},
    key::{Key, Kind, gradient},
    legend::tnum,
    motion,
    picture::Picture,
    ruler::{Ruler, VolumeInput},
    shadow,
    tooltip::Tooltip,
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
const ART_CAP: f32 = 116.;
const LABEL_HEIGHT: Pixels = px(13.);
const LABEL_GAP: Pixels = px(4.);
const LABEL_BOTTOM: Pixels = px(4.);
const RADIUS: f32 = 12.;
const MOVE: Duration = Duration::from_millis(235);
const KNOB_ROOM: f32 = if MOBILE { 9. } else { 6. };
const TRACK_Y: f32 = if MOBILE { 12. } else { 8. };
const LINK_HIT: f32 = if MOBILE { 44. } else { 34. };

struct Item<'a> {
    room: &'a TrayKey,
    /// The original room number, for keyboard shortcuts.
    index: usize,
    at: Bounds<Pixels>,
    first: bool,
    last: bool,
    raised: bool,
}

impl Item<'_> {
    fn grip(&self) -> Pixels {
        ROOM_GRIP.min(self.at.size.height * 0.3)
    }

    const fn strip(&self) -> Pixels {
        if self.room.group.is_some() && self.room.volume.is_some() {
            TILE_STRIP
        } else {
            px(0.)
        }
    }

    fn art(&self) -> Bounds<Pixels> {
        let top = self.grip();
        bounds(
            px(8.),
            top,
            self.at.size.width - px(16.),
            (self.at.size.height - top - self.strip() - LABEL_HEIGHT - LABEL_BOTTOM - LABEL_GAP)
                .max(px(1.)),
        )
    }
}

/// A group straddling a row break can trade places with adjacent solo rooms.
/// Leave larger groups in order when they have to span multiple rows.
fn keep_together(rooms: &mut [(usize, &TrayKey)], cols: usize) {
    for end in (cols..rooms.len()).step_by(cols) {
        let group = &rooms[end].1.group;
        if group.is_none() || rooms[end - 1].1.group != *group {
            continue;
        }
        let same = |room: &&(usize, &TrayKey)| room.1.group == *group;
        let left = rooms[..end].iter().rev().take_while(same).count();
        let right = rooms[end..].iter().take_while(same).count();
        if left + right > cols {
            continue;
        }
        let start = end - left;
        let stop = end + right;
        if let Some(after) = rooms.get(stop..stop + left)
            && after.iter().all(|(_, room)| room.group.is_none())
        {
            rooms[start..stop + left].rotate_right(left);
        } else if rooms[start - right..start]
            .iter()
            .all(|(_, room)| room.group.is_none())
        {
            rooms[start - right..stop].rotate_left(right);
        }
    }
}

/// Keep each group together at its coordinator's position. The gap closes only
/// between neighbours in the same group, so the row keeps its original width.
fn arrange<'a>(m: &Metrics, y: Pixels, rooms: &'a [TrayKey]) -> Vec<Item<'a>> {
    let mut ordered: Vec<_> = rooms.iter().enumerate().collect();
    ordered.sort_by_key(|(index, room)| {
        room.group
            .as_ref()
            .and_then(|group| rooms.iter().position(|key| &key.room == group))
            .unwrap_or(*index)
    });
    let selected = rooms
        .iter()
        .find(|room| room.selected)
        .and_then(|room| room.group.as_ref());
    let cols = tile_columns(rooms.len());
    keep_together(&mut ordered, cols);
    let rows = rooms.len().div_ceil(cols).max(1);
    let height = (m.tray - GUTTER * text::count(rows - 1)) / text::count(rows);
    let mut items = Vec::with_capacity(rooms.len());
    for (line, row) in ordered.chunks(cols).enumerate() {
        let together =
            |i: usize| i > 0 && row[i].1.group.is_some() && row[i].1.group == row[i - 1].1.group;
        let gaps = cols - 1 - (1..row.len()).filter(|&i| together(i)).count();
        let width = (m.dw - GUTTER * text::count(gaps)) / text::count(cols);
        let top = y + (height + GUTTER) * text::count(line);
        let mut x = MARGIN;
        for (i, &(index, room)) in row.iter().enumerate() {
            let last = i + 1 == row.len() || !together(i + 1);
            items.push(Item {
                room,
                index,
                at: bounds(x, top, width, height),
                first: !together(i),
                last,
                raised: room.selected || (selected.is_some() && room.group.as_ref() == selected),
            });
            x += width;
            if last {
                x += GUTTER;
            }
        }
    }
    items
}

fn part(part: &str, room: &RoomKey) -> ElementId {
    ElementId::Name(SharedString::from(format!("{part}:{room}")))
}

pub fn tray(
    frame: &Frame,
    state: &drag::State,
    window: &mut Window,
    cx: &mut App,
) -> Vec<AnyElement> {
    let rooms = &frame.vm.tray;
    let m = frame.metrics();
    let y = frame.at.tray_y;
    let items = arrange(m, y, rooms);
    let input = drag::Input::new(state, &items, &frame.emit, cx);
    if rooms.is_empty() {
        let w = (m.dw - GUTTER * text::count(GHOSTS - 1)) / text::count(GHOSTS);
        return (0..GHOSTS)
            .map(|i| {
                let x = MARGIN + (w + GUTTER) * text::count(i);
                place(Key::new(("ghost", i), Kind::Ghost), bounds(x, y, w, m.tray))
                    .into_any_element()
            })
            .collect();
    }
    let turning = window.use_keyed_state("tray-turning", cx, |_, _| None::<RoomKey>);
    let drag = state.read(cx).clone().filter(|d| d.lifted);
    let held = drag
        .as_ref()
        .and_then(|d| items.iter().position(|item| &item.room.room == d.source()));
    let mut stamp = String::new();
    for item in &items {
        let _ = write!(stamp, "{}:{};", item.room.room, item.first);
    }
    let stamp = SharedString::from(stamp);
    let mut layers = vec![input.clone().listener().into_any_element()];
    let mut cards = Vec::with_capacity(items.len());
    for (i, item) in items.iter().enumerate() {
        let lifted = held == Some(i);
        let receiver = drag.as_ref().is_some_and(|d| d.target == Some(i));
        let mut target = item.at;
        if let Some(d) = &drag
            && lifted
        {
            target.origin += d.offset;
        }
        let mut at = motion::glide(
            part("place", &item.room.room),
            &(stamp.clone(), lifted),
            target,
            if lifted { Duration::ZERO } else { MOVE },
            window,
            cx,
        );
        let pull = magnet::pull(item, i, drag.as_ref(), window, cx);
        at.origin += pull.card;
        let mut art = item.art();
        art.origin.x += pull.speaker.x;
        art.origin.y += pull.speaker.y.min(LABEL_GAP - px(1.));
        let first = item.first || lifted || held.is_some_and(|n| n + 1 == i);
        let last = item.last || lifted || held == Some(i + 1);
        let lit = receiver || (lifted && drag.as_ref().is_some_and(|d| d.separate));
        let name = item.room.name.clone();
        let draggable = input.enabled(i);
        let mut tile = place(div(), at)
            .id(part("room-item", &item.room.room))
            .debug_selector(move || format!("card-{name}"))
            .child(plate(frame, item, first, last, lit))
            .child(body(frame, item, art, draggable, &turning, cx));
        if draggable {
            tile = tile.child(grip(frame, item, &input, i, lifted));
        }
        if item.room.volume.is_some() {
            let mute = frame
                .emit
                .press(Intent::ToggleRoomMute(item.room.room.clone()));
            tile = tile.on_mouse_down(MouseButton::Right, move |_, window, cx| mute(window, cx));
        }
        if lifted {
            let theme = frame.theme;
            let lifted = tile
                .rounded(px(RADIUS))
                .shadow(vec![
                    shadow::outer(0., 3., 5., theme.key_shadow_2),
                    shadow::outer(0., 12., 22., theme.key_shadow_1),
                ])
                .opacity(
                    if lit || drag.as_ref().is_some_and(|d| d.target.is_some()) {
                        0.88
                    } else {
                        1.
                    },
                );
            cards.push(deferred(lifted).into_any_element());
        } else {
            // Draw every shadow behind every face so joined cards share a clean seam.
            let shade = outline(place(div(), at), first, last).shadow(vec![
                shadow::outer(0., 1., 1., frame.theme.key_shadow_1),
                shadow::outer(0., 2., 4., frame.theme.key_shadow_2),
            ]);
            layers.push(shade.into_any_element());
            cards.push(tile.into_any_element());
        }
    }
    layers.extend(cards);
    if held.is_none() {
        layers.extend(links(frame, &items));
    }
    layers
}

fn outline(face: gpui::Div, first: bool, last: bool) -> gpui::Div {
    face.when(first, |d| d.rounded_l(px(RADIUS)))
        .when(last, |d| d.rounded_r(px(RADIUS)))
}

fn plate(frame: &Frame, item: &Item, first: bool, last: bool, lit: bool) -> gpui::Div {
    let t = frame.theme;
    let (top, bottom) = if item.raised {
        (
            t.key_hover_top.blend(t.key_hi.opacity(0.75)),
            t.key_down_bot,
        )
    } else {
        (t.key_top, t.shell_bot.blend(t.plate))
    };
    // Soften the gradient without changing the card's average brightness.
    let rest = gradient(
        top.blend(bottom.opacity(0.1)),
        bottom.blend(top.opacity(0.1)),
    );
    let edge = if lit {
        t.acc_top
    } else if item.raised {
        t.sel
    } else if item.room.group.is_some() {
        t.ink_3
    } else {
        t.ink_4
    };
    let layer = || outline(div().absolute().top_0().left_0().size_full(), first, last);
    let plate = layer()
        .bg(rest)
        .shadow(vec![
            shadow::inner(0., 1.5, 0., t.key_hi),
            shadow::inner(0., -1.5, 0., t.key_shadow_2),
        ])
        .child(layer().bg(pattern_slash(t.ink.opacity(0.024), 1., 3.)))
        .border_t_1()
        .border_b_1()
        .when(last, gpui::Styled::border_r_1)
        .border_color(edge);
    if first {
        plate.border_l_1()
    } else {
        plate.child(
            div()
                .absolute()
                .top(px(1.))
                .bottom(px(1.))
                .left_0()
                .w(px(1.))
                .bg(t.groove_1),
        )
    }
}

fn grip(
    frame: &Frame,
    item: &Item,
    input: &drag::Input,
    i: usize,
    lifted: bool,
) -> impl IntoElement {
    let theme = frame.theme;
    let name = item.room.name.clone();
    let hint = if item.room.group.is_some() {
        "Pull away to separate"
    } else {
        "Drag onto another room to group"
    };
    let dots = (0..6_u8).map(move |n| {
        div()
            .absolute()
            .rounded_full()
            .size(px(2.5))
            .left(px(f32::from(n % 3) * 6.))
            .top(px(f32::from(n / 3) * 5.))
            .bg(if lifted {
                theme.ink
            } else {
                theme.ink_2.opacity(0.7)
            })
            .group_hover("room-grip", move |style| style.bg(theme.ink))
    });
    div()
        .id(part("grip", &item.room.room))
        .debug_selector(move || format!("grip-{name}"))
        .absolute()
        .top_0()
        .left_0()
        .w_full()
        .h(item.grip())
        .rounded_t(px(RADIUS))
        .group("room-grip")
        .flex()
        .justify_center()
        .items_center()
        .hover(move |style| style.bg(theme.glyph_hover))
        .tooltip(Tooltip::text(hint))
        .child(div().relative().w(px(14.5)).h(px(7.5)).children(dots))
        .child(
            div()
                .absolute()
                .bottom_0()
                .left(px(7.))
                .right(px(7.))
                .h(px(1.))
                .group_hover("room-grip", move |style| style.bg(theme.ink.opacity(0.15))),
        )
        .child(input.handle(i))
}

fn body(
    frame: &Frame,
    item: &Item,
    art: Bounds<Pixels>,
    draggable: bool,
    turning: &Entity<Option<RoomKey>>,
    cx: &App,
) -> gpui::Div {
    let room = item.room;
    let theme = frame.theme;
    let turned = turning.read(cx).as_ref() == Some(&room.room);
    let name = match room.volume {
        Some(volume) if turned => volume.to_string().into(),
        _ => room.name.clone(),
    };
    let top = if draggable { item.grip() } else { px(0.) };
    let width = item.at.size.width;
    let bottom = item.at.size.height - item.strip();
    let mut content = div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .child(picture(room, art))
        .child(
            div()
                .absolute()
                .top(top)
                .left_0()
                .w_full()
                .h(bottom - top)
                .id(part("face", &room.room))
                .hover(move |style| style.bg(theme.glyph_hover))
                .active(move |style| style.bg(theme.glyph_down))
                .child(
                    select_key(frame, item)
                        .flex_col()
                        .justify_end()
                        .pb(LABEL_BOTTOM)
                        .child(label(frame, item, name).max_w(width - px(6.))),
                )
                .children(room.volume.map(|_| hold_to_mute(frame, room, width))),
        );
    if let Some(volume) = room.volume
        && room.group.is_some()
    {
        let name = room.name.clone();
        content = content.child(
            slider(frame, room, volume, width - px(16.), turning)
                .debug_selector(move || format!("volume-{name}"))
                .top(bottom)
                .left(px(8.)),
        );
    }
    content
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

fn ink(frame: &Frame, item: &Item) -> gpui::Hsla {
    match (item.room.offline(), item.raised) {
        (true, _) => frame.theme.ink_3,
        (false, true) => frame.theme.ink,
        (false, false) => frame.theme.ink_2,
    }
}

fn label(frame: &Frame, item: &Item, text: SharedString) -> gpui::Div {
    div()
        .truncate()
        .text_size(px(11.))
        .line_height(LABEL_HEIGHT)
        .font_weight(FontWeight::SEMIBOLD)
        .font_features(tnum())
        .text_color(ink(frame, item))
        .child(text)
}

/// A long press on the card face mutes the room where a finger has no second button.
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

/// A single control straddles each seam. With three rooms, each seam
/// releases its outer card. Any member can also be pulled out by its grip.
fn links(frame: &Frame, items: &[Item]) -> Vec<AnyElement> {
    let mut buttons = Vec::new();
    for (i, item) in items.iter().enumerate() {
        if item.room.group.is_none() {
            continue;
        }
        let (room, x) = if !item.first {
            let left = &items[i - 1];
            let take_left = if left.first && item.last {
                item.room.selected
                    || (!left.room.selected && item.room.group.as_ref() == Some(&item.room.room))
            } else {
                left.first
            };
            (
                if take_left { left.room } else { item.room },
                item.at.left(),
            )
        } else if item.last {
            // A group that wraps onto another row can have a single card there.
            (item.room, item.at.right() - px(LINK_HIT / 2.))
        } else {
            continue;
        };
        let at = bounds(
            x - px(LINK_HIT / 2.),
            item.at.top(),
            px(LINK_HIT),
            item.grip(),
        );
        buttons.push(link(frame, room, at, i).into_any_element());
    }
    buttons
}

fn link(frame: &Frame, room: &TrayKey, at: Bounds<Pixels>, index: usize) -> impl IntoElement {
    let t = frame.theme;
    let name = room.name.clone();
    let pending = room.pending || room.offline();
    let badge = div()
        .flex()
        .items_center()
        .justify_center()
        .w(px(24.))
        .h(px(17.))
        .rounded(px(8.))
        .bg(gradient(t.key_hover_top, t.key_bot))
        .shadow(vec![
            shadow::ring(1., t.groove_1),
            shadow::inner(0., 1., 0., t.key_hi),
            shadow::outer(0., 1., 3., t.key_shadow_1),
        ])
        .child(
            icon(Icon::Link, px(19.), if pending { t.ink_3 } else { t.ink })
                .group_hover("room-link", move |style| style.text_color(t.acc_top)),
        );
    place(div(), at)
        .occlude()
        .group("room-link")
        .debug_selector(move || format!("link-{name}"))
        .child(
            Key::new(("room-link", index), Kind::Bare)
                .size_full()
                .disabled(room.offline())
                .tooltip(format!("Separate {}", room.name))
                .on_press(frame.emit.press(Intent::LeaveRoom(room.room.clone())))
                .child(badge),
        )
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
        .map(|item| picture(item.room, item.art()))
        .collect()
}
