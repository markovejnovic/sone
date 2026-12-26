use gpui::{
    AnyElement, App, Bounds, ElementId, FontWeight, InteractiveElement as _, IntoElement,
    MouseButton, ParentElement as _, Pixels, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div, point, px, size,
};
use sone_kit::{
    layout::{FADER, MARGIN, MOBILE, TITLE_STRIP, TRACK_HEIGHT},
    vm::{Gesture, Intent, Member, RoomKey, RoomsSheet, SheetGroup, SheetRoom},
};
use sone_ui::{
    icon::{Icon, icon},
    key::{Key, Kind},
    legend::{Caps, caps, numeral},
    picture::Picture,
    ruler::{Ruler, VolumeInput},
};
use sone_units::Volume;

use crate::frame::{Frame, bounds, place};

const CORNER: f32 = 18.;
const HANDLE_H: f32 = 18.;
/// How far down the handle is dragged to put the sheet away.
const SWIPE: Pixels = px(24.);
const CHIPS_H: f32 = 40.;
const CHIP_H: f32 = 30.;
const CHIP_W: f32 = 124.;
const MESSAGE_H: f32 = 18.;
const ROW_PAD: f32 = 7.;
/// Where a slider's track runs, under its label.
const TRACK_Y: f32 = if MOBILE { 30. } else { 24. };
const GROUP_PAD: f32 = 8.;
const ART: f32 = 44.;
const ART_INSET: f32 = 3.;
const BUTTON: f32 = 30.;
const GAP: f32 = 10.;

pub fn sheet(frame: &Frame, rooms: &RoomsSheet, window: &mut Window, cx: &mut App) -> AnyElement {
    let m = frame.metrics();
    let theme = frame.theme;
    let height = m.window.height - TITLE_STRIP;
    let row_h = 2.0f32.mul_add(ROW_PAD, f32::from(FADER));
    let group_h = 2.0f32.mul_add(GROUP_PAD, f32::from(FADER));
    let message_h = rooms.message.as_ref().map_or(0., |_| MESSAGE_H);
    let group = rooms.group.map(|group| group_row(frame, group, group_h));
    let fixed = HANDLE_H + CHIPS_H + message_h + group.as_ref().map_or(0., |_| group_h);
    // A list too long to show whole scrolls, so its sliders leave the wheel to it.
    let overflows = px(row_h * crate::text::count(rooms.rooms.len())) > height - px(fixed);
    let list = div()
        .id("sheet-rooms")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .px(MARGIN)
        .children(
            rooms
                .rooms
                .iter()
                .map(|room| room_row(frame, room, row_h, overflows)),
        );
    place(div(), bounds(px(0.), TITLE_STRIP, m.window.width, height))
        .occlude()
        .flex()
        .flex_col()
        .rounded_t(px(CORNER))
        .bg(theme.display)
        .child(handle(frame, window, cx))
        .child(chips(frame, rooms))
        .children(rooms.message.as_ref().map(|message| {
            div()
                .flex_none()
                .h(px(MESSAGE_H))
                .px(MARGIN)
                .truncate()
                .text_size(px(12.))
                .text_color(theme.ink)
                .child(message.clone())
        }))
        .child(list)
        .children(group)
        .into_any_element()
}

/// The bar at the top of the sheet, which a press or a swipe down puts away.
fn handle(frame: &Frame, window: &mut Window, cx: &mut App) -> impl IntoElement {
    let pressed = window.use_keyed_state("sheet-handle", cx, |_, _| None::<Pixels>);
    let close = frame.emit.press(Intent::ToggleRooms);
    let tap = frame.emit.press(Intent::ToggleRooms);
    div()
        .id("sheet-handle")
        .flex_none()
        .h(px(HANDLE_H))
        .flex()
        .justify_center()
        .items_center()
        .cursor_pointer()
        .child(
            div()
                .w(px(40.))
                .h(px(4.))
                .rounded(px(2.))
                .bg(frame.theme.ink_3),
        )
        .on_mouse_down(MouseButton::Left, {
            let pressed = pressed.clone();
            move |event, _, cx| pressed.update(cx, |at, _| *at = Some(event.position.y))
        })
        .on_mouse_up(MouseButton::Left, {
            let pressed = pressed.clone();
            move |_, window, cx| {
                if pressed.update(cx, |at, _| at.take()).is_some() {
                    tap(window, cx);
                }
            }
        })
        .on_mouse_up_out(MouseButton::Left, move |event, window, cx| {
            let from = pressed.update(cx, |at, _| at.take());
            if from.is_some_and(|from| event.position.y - from > SWIPE) {
                close(window, cx);
            }
        })
}

fn chips(frame: &Frame, rooms: &RoomsSheet) -> impl IntoElement {
    let chip = |id: &'static str, legend: &'static str, enabled: bool, intent: Intent| {
        Key::new(id, Kind::Raised)
            .legend(legend)
            .disabled(!enabled)
            .on_press(frame.emit.press(intent))
            .w(px(CHIP_W))
            .h(px(CHIP_H))
    };
    div()
        .flex_none()
        .h(px(CHIPS_H))
        .px(MARGIN)
        .flex()
        .gap(px(GAP))
        .child(chip(
            "group-all",
            "EVERYWHERE",
            rooms.can_group_all,
            Intent::GroupAll,
        ))
        .child(chip(
            "ungroup-all",
            "UNGROUP ALL",
            rooms.can_ungroup_all,
            Intent::UngroupAll,
        ))
}

fn part(part: &str, room: &RoomKey) -> ElementId {
    ElementId::Name(SharedString::from(format!("{part}:{room}")))
}

fn room_row(frame: &Frame, room: &SheetRoom, height: f32, overflows: bool) -> impl IntoElement {
    let m = frame.metrics();
    let width = m.dw - px(2.0f32.mul_add(GAP, ART + BUTTON));
    let checked = matches!(room.member, Member::In { .. });
    let mut tick = Key::new(part("sheet-tick", &room.room), Kind::Latch { on: checked })
        .disabled(room.pending || room.locked && !checked)
        .tooltip(if checked {
            "Take out of the group"
        } else {
            "Add to the group"
        })
        .size(px(BUTTON));
    if checked {
        tick = tick.icon(Icon::Check);
    }
    if !room.locked {
        tick = tick.on_press(frame.emit.press(Intent::ToggleMember(room.room.clone())));
    }
    div()
        .h(px(height))
        .flex()
        .items_center()
        .gap(px(GAP))
        .child(art(frame, room))
        .child(match &room.member {
            Member::In {
                volume: Some(volume),
                muted,
            } => room_slider(frame, room, *volume, *muted, width, overflows).into_any_element(),
            Member::In { volume: None, .. } => labels(frame, room, None, width).into_any_element(),
            Member::Out { note } => {
                labels(frame, room, Some(note.clone()), width).into_any_element()
            }
        })
        .child(tick)
}

fn art(frame: &Frame, room: &SheetRoom) -> Key {
    let area = art_area();
    let picture = Picture::fit(
        part("sheet-picture", &room.room),
        room.art,
        area,
        Some(area.size.width),
    )
    .state(room.picture);
    let muted = matches!(room.member, Member::In { muted: true, .. });
    let grouped = matches!(
        room.member,
        Member::In {
            volume: Some(_),
            ..
        }
    );
    let kind = if grouped { Kind::Raised } else { Kind::Plate };
    let mut key = Key::new(part("sheet-mute", &room.room), kind)
        .size(px(ART))
        .child(picture)
        .children(muted.then(|| {
            icon(Icon::SpeakerMute, px(14.), frame.theme.ink)
                .absolute()
                .right(px(2.))
                .bottom(px(2.))
        }));
    if grouped {
        key = key
            .tooltip(if muted { "Unmute" } else { "Mute" })
            .on_press(frame.emit.press(Intent::ToggleRoomMute(room.room.clone())));
    }
    key
}

fn art_area() -> Bounds<Pixels> {
    let side = px(2.0f32.mul_add(-ART_INSET, ART));
    Bounds::new(point(px(ART_INSET), px(ART_INSET)), size(side, side))
}

/// The pictures the sheet draws, so they can be made before it is first shown.
pub fn pictures(rooms: &RoomsSheet) -> impl Iterator<Item = Picture> {
    let area = art_area();
    rooms.rooms.iter().map(move |room| {
        Picture::fit(
            part("sheet-picture", &room.room),
            room.art,
            area,
            Some(area.size.width),
        )
        .state(room.picture)
    })
}

fn name(frame: &Frame, room: &SheetRoom, width: Pixels) -> gpui::Div {
    let ink = if matches!(room.member, Member::In { .. }) {
        frame.theme.ink
    } else {
        frame.theme.ink_2
    };
    div()
        .w(width)
        .truncate()
        .text_size(px(13.))
        .line_height(px(16.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(ink)
        .child(room.name.clone())
}

fn labels(frame: &Frame, room: &SheetRoom, note: Option<SharedString>, width: Pixels) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .w(width)
        .child(name(frame, room, width))
        .children(note.map(|note| {
            div()
                .w(width)
                .truncate()
                .text_size(px(11.))
                .line_height(px(15.))
                .text_color(frame.theme.ink_3)
                .child(note)
        }))
}

/// A label and a numeral over the same ruler as the main screen's.
fn slider(
    frame: &Frame,
    width: Pixels,
    label: AnyElement,
    ruler: Ruler,
    input: VolumeInput,
    volume: Option<Volume>,
) -> gpui::Div {
    let track = Bounds::new(point(px(0.), px(TRACK_Y)), size(width, px(TRACK_HEIGHT)));
    div()
        .relative()
        .w(width)
        .h(FADER)
        .child(label)
        .children(volume.map(|volume| {
            numeral(
                volume.to_string(),
                px(13.),
                FontWeight::SEMIBOLD,
                frame.theme.ink,
            )
            .line_height(px(14.))
            .absolute()
            .right_0()
            .top_0()
        }))
        .child(ruler.absolute().left_0().top(px(TRACK_Y)))
        .child(input.track(track))
}

fn room_slider(
    frame: &Frame,
    room: &SheetRoom,
    volume: Volume,
    muted: bool,
    width: Pixels,
    overflows: bool,
) -> gpui::Div {
    let ruler = Ruler::new(part("sheet-ruler", &room.room), width, Some(volume)).muted(muted);
    let (emit, key) = (frame.emit.clone(), room.room.clone());
    let (steps, stepped) = (frame.emit.clone(), room.room.clone());
    let mut input = VolumeInput::new(part("sheet-volume", &room.room), Some(volume))
        .on_volume(move |gesture: Gesture<Volume>, window, cx| {
            emit.send(Intent::RoomVolume(key.clone(), gesture), window, cx);
        })
        .on_step(move |by, window, cx| {
            steps.send(Intent::RoomVolumeStep(stepped.clone(), by), window, cx);
        });
    if overflows {
        input = input.leave_scroll();
    }
    // The name stops short of the numeral at the other end of the line.
    let label = name(frame, room, width - px(32.))
        .absolute()
        .left_0()
        .top_0()
        .into_any_element();
    slider(frame, width, label, ruler, input, Some(volume))
}

fn group_row(frame: &Frame, group: SheetGroup, height: f32) -> gpui::Div {
    let width = frame.metrics().dw - px(BUTTON + GAP);
    let ruler = Ruler::new("sheet-group-ruler", width, group.volume).muted(group.muted);
    let steps = frame.emit.clone();
    let input = VolumeInput::new("sheet-group-volume", group.volume)
        .on_volume(frame.emit.gesture(Intent::Volume))
        .on_step(move |by, window, cx| steps.send(Intent::VolumeStep(by), window, cx));
    let label = caps(Caps::Fader, "GROUP VOLUME", frame.theme.ink_2)
        .absolute()
        .left_0()
        .top_0()
        .into_any_element();
    let (glyph, tooltip) = if group.muted {
        (Icon::SpeakerMute, "Unmute the group (M)")
    } else {
        (Icon::Speaker, "Mute the group (M)")
    };
    let mute = Key::new("sheet-group-mute", Kind::Latch { on: group.muted })
        .icon(glyph)
        .tooltip(tooltip)
        .on_press(frame.emit.press(Intent::ToggleMute))
        .size(px(BUTTON));
    div()
        .flex_none()
        .h(px(height))
        .px(MARGIN)
        .border_t_1()
        .border_color(frame.theme.display_edge)
        .flex()
        .items_center()
        .gap(px(GAP))
        .child(slider(frame, width, label, ruler, input, group.volume))
        .child(mute)
}
