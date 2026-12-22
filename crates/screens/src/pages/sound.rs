//! The Sound page (design.md 6.2): tone, then whatever the room's hardware offers.
//!
//! Bass and treble first. A home-theatre room adds `LOUDNESS` `NIGHT`
//! `SPEECH` under a printed `HOME THEATRE` bracket and the surround channel row; any other room
//! gets a `LOUDNESS` key over two columns. A stereo pair adds balance, a room with a sub the sub
//! channel row. Capability comes from the view model, never from the room's name.

use dial_kit::{
    layout::{BALANCE_PAD, BRACKET_ROW_GAP, FADER, GUTTER, PageLayout},
    vm::{Art, Channel, Control, Current, HomeTheatre, Intent, SoundPage},
};
use dial_ui::{
    fader::Fader,
    icon::Icon,
    key::{Key, Kind},
    picture::Picture,
    print::BracketAbove,
};
use gpui::{AnyElement, Bounds, ElementId, IntoElement, Pixels, Styled as _, point, px, size};

use crate::frame::{Frame, place};

/// Bass is this much short of its two columns on the right, treble as far in from the left.
const TONE_INSET: f32 = 6.;
/// A channel row's picture box, the fader's start after it, and the lamp key.
const PICTURE_BOX: f32 = 44.;
const FADER_LEFT: f32 = PICTURE_BOX + 4.;
const LAMP_W: f32 = 44.;
const LAMP_GAP: f32 = 12.;
/// Balance is inset this far at both ends, so its printed `L` and `R` stay on the page.
const BALANCE_INSET: f32 = 12.;

/// The page, in page coordinates.
pub fn page(frame: &Frame, current: &Current, layout: &PageLayout) -> Vec<AnyElement> {
    let m = &frame.m;
    let sound = &current.sound;
    let (gap, latch_h) = (layout.gap, layout.latch_key);
    let half = m.span(2) - px(TONE_INSET);
    let mut out = vec![
        Fader::tone("bass", half, sound.bass)
            .label("BASS")
            .tooltip("Bass")
            .flash(frame.flash(&Control::Bass))
            .on_change(frame.emit.gesture(Intent::Bass))
            .absolute()
            .left_0()
            .top(px(0.))
            .into_any_element(),
        Fader::tone("treble", half, sound.treble)
            .label("TREBLE")
            .tooltip("Treble")
            .flash(frame.flash(&Control::Treble))
            .on_change(frame.emit.gesture(Intent::Treble))
            .absolute()
            .left(page_col(frame, 2) + px(TONE_INSET))
            .top(px(0.))
            .into_any_element(),
    ];
    let y = FADER;
    let (rows, bottom) = sound.home_theatre.map_or_else(
        || loudness_row(frame, sound, y, latch_h, gap),
        |home_theatre| home_theatre_rows(frame, sound, home_theatre, y, latch_h, gap),
    );
    out.extend(rows);
    out.extend(pair_and_sub_rows(frame, sound, bottom, gap));
    out
}

/// `LOUDNESS` `NIGHT` `SPEECH` under the bracket, then the surround channel row; and the
/// bottom of the surround row.
fn home_theatre_rows(
    frame: &Frame,
    sound: &SoundPage,
    home_theatre: HomeTheatre,
    top: Pixels,
    latch_h: Pixels,
    gap: Pixels,
) -> (Vec<AnyElement>, Pixels) {
    let dw = frame.m.dw;
    let y = top + BRACKET_ROW_GAP;
    let w = (dw - GUTTER * 2.) / 3.;
    let x = |i: f32| (w + GUTTER) * i;
    let latches = [
        latch(
            frame,
            "loudness",
            Icon::Loudness,
            "LOUDNESS",
            sound.loudness,
            &Control::Loudness,
            "Loudness on or off",
            Intent::Loudness(!sound.loudness),
        ),
        latch(
            frame,
            "night",
            Icon::Moon,
            "NIGHT",
            home_theatre.night,
            &Control::Night,
            "Night sound on or off",
            Intent::Night(!home_theatre.night),
        ),
        latch(
            frame,
            "speech",
            Icon::Speech,
            "SPEECH",
            home_theatre.speech,
            &Control::Speech,
            "Speech enhancement on or off",
            Intent::Speech(!home_theatre.speech),
        ),
    ];
    let mut out: Vec<AnyElement> = latches
        .into_iter()
        .zip([0., 1., 2.])
        .map(|(key, i)| place(key, x(i), y, w, latch_h).into_any_element())
        .collect();
    out.push(BracketAbove::new("HOME THEATRE", x(1.), dw, y).into_any_element());
    let row = y + latch_h + gap;
    let pictures = [(0., 6.), (18., 9.)].map(|(dx, dy)| {
        Picture::fit(
            if dx == 0. {
                "surround-left"
            } else {
                "surround-right"
            },
            Art::Play1,
            Bounds::new(point(px(dx), row + px(dy)), size(px(22.), px(30.))),
            None,
        )
        .into_any_element()
    });
    out.extend(pictures);
    out.extend(channel_row(
        frame,
        ChannelRow {
            id: "surround",
            label: "SURROUND LEVEL",
            channel: home_theatre.surround,
            level: Control::SurroundLevel,
            lamp: Control::Surround,
            icon: Icon::Surround,
            tooltips: ["Surround level", "Surround on or off"],
            switch: Intent::Surround(!home_theatre.surround.on),
            gesture: Intent::SurroundLevel,
        },
        row,
    ));
    (out, row + FADER)
}

/// `LOUDNESS` over two columns, and its bottom.
fn loudness_row(
    frame: &Frame,
    sound: &SoundPage,
    top: Pixels,
    latch_h: Pixels,
    gap: Pixels,
) -> (Vec<AnyElement>, Pixels) {
    let y = top + gap;
    let loudness = latch(
        frame,
        "loudness",
        Icon::Loudness,
        "LOUDNESS",
        sound.loudness,
        &Control::Loudness,
        "Loudness on or off",
        Intent::Loudness(!sound.loudness),
    );
    let row = place(loudness, px(0.), y, frame.m.span(2), latch_h).into_any_element();
    (vec![row], y + latch_h)
}

/// Balance for a stereo pair and the sub channel row for a room with a sub, under whatever the
/// room's other rows end at `top`; any room can have either (design.md 6.2).
fn pair_and_sub_rows(
    frame: &Frame,
    sound: &SoundPage,
    top: Pixels,
    gap: Pixels,
) -> Vec<AnyElement> {
    let dw = frame.m.dw;
    let mut out = Vec::new();
    let mut y = top + gap;
    if let Some(balance) = sound.balance {
        out.push(
            Fader::balance("balance", dw - px(BALANCE_INSET * 2.), balance)
                .label("BALANCE")
                .tooltip("Balance")
                .flash(frame.flash(&Control::Balance))
                .on_change(frame.emit.gesture(Intent::Balance))
                .absolute()
                .left(px(BALANCE_INSET))
                .top(y)
                .into_any_element(),
        );
        y += FADER + gap + BALANCE_PAD;
    }
    if let Some(sub) = sound.sub {
        out.push(
            Picture::fit(
                "sub-picture",
                Art::Sub,
                Bounds::new(point(px(2.), y + px(5.)), size(px(36.), px(32.))),
                None,
            )
            .into_any_element(),
        );
        out.extend(channel_row(
            frame,
            ChannelRow {
                id: "sub",
                label: "SUB LEVEL",
                channel: sub,
                level: Control::SubLevel,
                lamp: Control::Sub,
                icon: Icon::Sub,
                tooltips: ["Sub level", "Sub on or off"],
                switch: Intent::Sub(!sub.on),
                gesture: Intent::SubLevel,
            },
            y,
        ));
    }
    out
}

/// A page latch key: an icon over its legend, lit while on.
#[expect(
    clippy::too_many_arguments,
    reason = "one call per latch reads as a table; a struct would only rename the arguments"
)]
fn latch(
    frame: &Frame,
    id: &'static str,
    icon: Icon,
    legend: &'static str,
    on: bool,
    control: &Control,
    tooltip: &'static str,
    intent: Intent,
) -> Key {
    Key::new(id, Kind::Latch { on })
        .flash(frame.flash(control))
        .icon(icon)
        .legend(legend)
        .stacked()
        .tooltip(tooltip)
        .on_press(frame.emit.press(intent))
}

/// What a channel row shows and sends.
struct ChannelRow {
    id: &'static str,
    label: &'static str,
    channel: Channel,
    level: Control,
    lamp: Control,
    icon: Icon,
    /// The fader's and the lamp's tooltips.
    tooltips: [&'static str; 2],
    /// What the lamp key sends: the switch flipped.
    switch: Intent,
    gesture: fn(dial_kit::vm::Gesture<i8>) -> Intent,
}

/// A channel row's fader and lamp key (design.md 5.7); the caller draws the picture box.
fn channel_row(frame: &Frame, row: ChannelRow, y: Pixels) -> Vec<AnyElement> {
    let dw = frame.m.dw;
    let fader_w = dw - px(FADER_LEFT + LAMP_W + LAMP_GAP);
    let on = row.channel.on;
    let fader = Fader::level(row.id, fader_w, row.channel.level)
        .label(row.label)
        .disabled(!on)
        .tooltip(row.tooltips[0])
        .flash(frame.flash(&row.level))
        .on_change(frame.emit.gesture(row.gesture))
        .absolute()
        .left(px(FADER_LEFT))
        .top(y);
    let lamp = Key::new(
        ElementId::Name(format!("lamp-{}", row.id).into()),
        Kind::Latch { on },
    )
    .flash(frame.flash(&row.lamp))
    .icon(row.icon)
    .icon_size(px(18.))
    .tooltip(row.tooltips[1])
    .on_press(frame.emit.press(row.switch));
    vec![
        fader.into_any_element(),
        place(lamp, dw - px(LAMP_W), y, px(LAMP_W), FADER).into_any_element(),
    ]
}

/// The x of column `i` inside the page.
fn page_col(frame: &Frame, i: usize) -> Pixels {
    frame.m.col_x(i) - frame.m.col_x(0)
}
