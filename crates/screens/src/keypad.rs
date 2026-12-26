use gpui::{AnyElement, IntoElement, Pixels, px};
use sone_kit::vm::{Center, Intent, Phase, Plate};
use sone_ui::{
    icon::Icon,
    key::{Key, Kind},
};

use crate::frame::{Frame, bounds, place};

const TV_ICON_PT: f32 = 16.;

pub fn transport_row(frame: &Frame, y: Pixels) -> Vec<AnyElement> {
    let m = frame.metrics();
    let current = frame.current();
    if frame.vm.phase == Phase::NoneFound {
        let search = Key::new("search-again", Kind::Accent)
            .icon(Icon::Retry)
            .legend("SEARCH AGAIN")
            .tooltip("Search again")
            .on_press(frame.emit.press(Intent::SearchAgain));
        return vec![place(search, bounds(m.col_x(0), y, m.span(4), m.key)).into_any_element()];
    }
    let transport = current.map(|current| &current.transport);
    let previous = Key::new("previous", Kind::Outline)
        .icon(Icon::Prev)
        .disabled(!transport.is_some_and(|keys| keys.previous))
        .tooltip("Previous track (,)")
        .on_press(frame.emit.press(Intent::Previous));
    let next = Key::new("next", Kind::Outline)
        .icon(Icon::Next)
        .disabled(!transport.is_some_and(|keys| keys.next))
        .tooltip("Next track (.)")
        .on_press(frame.emit.press(Intent::Next));
    let center = transport.map_or(&Center::Disabled, |keys| &keys.center);
    vec![
        place(previous, bounds(m.col_x(0), y, m.col, m.key)).into_any_element(),
        place(
            centre_key(frame, center),
            bounds(m.col_x(1), y, m.span(2), m.key),
        )
        .into_any_element(),
        place(next, bounds(m.col_x(3), y, m.col, m.key)).into_any_element(),
    ]
}

fn centre_key(frame: &Frame, center: &Center) -> Key {
    let accent = |icon, tooltip| {
        Key::new("play-pause", Kind::Accent)
            .icon(icon)
            .tooltip(tooltip)
            .on_press(frame.emit.press(Intent::PlayPause))
    };
    match center {
        Center::Play => accent(Icon::Play, "Play (Space)"),
        Center::Pause => accent(Icon::Pause, "Pause (Space)"),
        Center::Stop => accent(Icon::Stop, "Stop (Space)"),
        Center::Plate(plate) => {
            let key = Key::new("play-pause", Kind::Plate)
                .legend(plate.label())
                .tooltip("This source can't be paused, use Mute (M)");
            match plate {
                Plate::Tv => key.icon(Icon::Tv).icon_size(px(TV_ICON_PT)),
                Plate::LineIn | Plate::Source(_) | Plate::Unnamed => key,
            }
        }
        Center::Disabled => Key::new("play-pause", Kind::Accent)
            .icon(Icon::Play)
            .disabled(true),
    }
}
