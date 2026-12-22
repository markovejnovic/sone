//! The transport row, the keypad's last (design.md 6.1).
//!
//! The transport row's centre key follows the coordinator's transport actions as the view model
//! reports them: a vermilion play, pause or stop, the inert TV plate, or a disabled play. With no
//! speakers found the transport row becomes one `SEARCH AGAIN` key.

use dial_kit::vm::{Center, Intent, Phase};
use dial_ui::{
    icon::Icon,
    key::{Key, Kind},
};
use gpui::{AnyElement, IntoElement, Pixels, px};

use crate::frame::{Frame, place};

/// `⏮`, the centre key and `⏭`; or `SEARCH AGAIN` when nothing answered.
pub fn transport_row(frame: &Frame, y: Pixels) -> Vec<AnyElement> {
    let m = &frame.m;
    let current = frame.current();
    if frame.vm.phase == Phase::NoneFound {
        let search = Key::new("search-again", Kind::Accent)
            .icon(Icon::Retry)
            .legend("SEARCH AGAIN")
            .tooltip("Search again")
            .on_press(frame.emit.press(Intent::SearchAgain));
        return vec![place(search, m.col_x(0), y, m.span(4), m.key).into_any_element()];
    }
    let transport = current.map(|current| &current.transport);
    let previous = Key::new("previous", Kind::Raised)
        .icon(Icon::Prev)
        .disabled(!transport.is_some_and(|keys| keys.previous))
        .tooltip("Previous track (,)")
        .on_press(frame.emit.press(Intent::Previous));
    let next = Key::new("next", Kind::Raised)
        .icon(Icon::Next)
        .disabled(!transport.is_some_and(|keys| keys.next))
        .tooltip("Next track (.)")
        .on_press(frame.emit.press(Intent::Next));
    let center = transport.map_or(&Center::Disabled, |keys| &keys.center);
    vec![
        place(previous, m.col_x(0), y, m.col, m.key).into_any_element(),
        place(centre_key(frame, center), m.col_x(1), y, m.span(2), m.key).into_any_element(),
        place(next, m.col_x(3), y, m.col, m.key).into_any_element(),
    ]
}

/// The play position (design.md 6.1).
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
        Center::Plate(label) => {
            let plate = Key::new("play-pause", Kind::Plate)
                .legend(label.clone())
                .tooltip("This source can't be paused, use Mute (M)");
            if label.starts_with("TV") {
                plate.icon(Icon::Tv).icon_size(px(16.))
            } else {
                plate
            }
        }
        Center::Disabled => Key::new("play-pause", Kind::Accent)
            .icon(Icon::Play)
            .disabled(true),
    }
}
