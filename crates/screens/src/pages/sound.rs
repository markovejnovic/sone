use gpui::{AnyElement, Bounds, ElementId, IntoElement, Pixels, Styled as _, point, px, size};
use sone_kit::{
    layout::{BALANCE_PAD, BRACKET_ROW_GAP, FADER, GUTTER, PageLayout, SOUND_INSET},
    vm::{Art, Channel, Control, Current, Gesture, HomeTheatre, Intent, SoundPage},
};
use sone_ui::{
    fader::Fader,
    icon::Icon,
    key::{Key, Kind},
    picture::Picture,
    print::BracketAbove,
};
use sone_units::Level;

use crate::frame::{Frame, bounds, place};

const TONE_INSET: f32 = 6.;
const PICTURE_BOX: f32 = 44.;
const FADER_LEFT: f32 = PICTURE_BOX + 4.;
const LAMP_W: f32 = 44.;
const LAMP_GAP: f32 = 12.;
const BALANCE_INSET: f32 = 12.;

pub fn page(frame: &Frame, current: &Current, layout: &PageLayout) -> Vec<AnyElement> {
    let m = frame.metrics();
    let sound = &current.sound;
    let half = m.span(2) - SOUND_INSET - px(TONE_INSET);
    let mut out = vec![
        Fader::tone("bass", half, sound.bass)
            .label("BASS")
            .tooltip("Bass")
            .flash(frame.flash(Control::Bass))
            .on_change(frame.emit.gesture(Intent::Bass))
            .absolute()
            .left_0()
            .top(px(0.))
            .into_any_element(),
        Fader::tone("treble", half, sound.treble)
            .label("TREBLE")
            .tooltip("Treble")
            .flash(frame.flash(Control::Treble))
            .on_change(frame.emit.gesture(Intent::Treble))
            .absolute()
            .left(m.dw - SOUND_INSET * 2. - half)
            .top(px(0.))
            .into_any_element(),
    ];
    let y = FADER;
    let (rows, bottom) = sound.home_theatre.map_or_else(
        || loudness_row(frame, sound, layout, y),
        |home_theatre| home_theatre_rows(frame, sound, home_theatre, layout, y),
    );
    out.extend(rows);
    out.extend(pair_and_sub_rows(frame, sound, layout, bottom));
    out
}

fn home_theatre_rows(
    frame: &Frame,
    sound: &SoundPage,
    home_theatre: HomeTheatre,
    layout: &PageLayout,
    top: Pixels,
) -> (Vec<AnyElement>, Pixels) {
    let dw = frame.metrics().dw - SOUND_INSET * 2.;
    let y = top + BRACKET_ROW_GAP;
    let w = (dw - GUTTER * 2.) / 3.;
    let x = |i: f32| (w + GUTTER) * i;
    let latches = [
        loudness_latch(sound),
        Latch {
            id: "night",
            icon: Icon::Moon,
            legend: "NIGHT",
            on: home_theatre.night,
            control: Control::Night,
            tooltip: "Night sound on or off",
            switch: Intent::Night,
        },
        Latch {
            id: "speech",
            icon: Icon::Speech,
            legend: "SPEECH",
            on: home_theatre.speech,
            control: Control::Speech,
            tooltip: "Speech enhancement on or off",
            switch: Intent::Speech,
        },
    ];
    let mut out: Vec<AnyElement> = latches
        .into_iter()
        .zip([0., 1., 2.])
        .map(|(latch, i)| {
            place(latch.key(frame), bounds(x(i), y, w, layout.latch_key)).into_any_element()
        })
        .collect();
    out.push(BracketAbove::new("HOME THEATRE", x(1.), dw, y).into_any_element());
    let row = y + layout.latch_key + layout.gap;
    let pictures = [("surround-left", 0., 6.), ("surround-right", 18., 9.)].map(|(id, dx, dy)| {
        Picture::fit(
            id,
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
            level_tooltip: "Surround level",
            lamp_tooltip: "Surround on or off",
            switch: Intent::Surround(!home_theatre.surround.on),
            gesture: Intent::SurroundLevel,
        },
        row,
    ));
    (out, row + FADER)
}

fn loudness_row(
    frame: &Frame,
    sound: &SoundPage,
    layout: &PageLayout,
    top: Pixels,
) -> (Vec<AnyElement>, Pixels) {
    let y = top + BRACKET_ROW_GAP;
    let loudness = loudness_latch(sound).key(frame);
    let row = place(
        loudness,
        bounds(
            px(0.),
            y,
            frame.metrics().span(2) - SOUND_INSET,
            layout.latch_key,
        ),
    )
    .into_any_element();
    (vec![row], y + layout.latch_key)
}

fn pair_and_sub_rows(
    frame: &Frame,
    sound: &SoundPage,
    layout: &PageLayout,
    top: Pixels,
) -> Vec<AnyElement> {
    let dw = frame.metrics().dw - SOUND_INSET * 2.;
    let mut out = Vec::new();
    let mut y = top + layout.gap;
    if let Some(balance) = sound.balance {
        out.push(
            Fader::balance("balance", dw - px(BALANCE_INSET * 2.), balance)
                .label("BALANCE")
                .tooltip("Balance")
                .flash(frame.flash(Control::Balance))
                .on_change(frame.emit.gesture(Intent::Balance))
                .absolute()
                .left(px(BALANCE_INSET))
                .top(y)
                .into_any_element(),
        );
        y += FADER + layout.gap + BALANCE_PAD;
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
                level_tooltip: "Sub level",
                lamp_tooltip: "Sub on or off",
                switch: Intent::Sub(!sub.on),
                gesture: Intent::SubLevel,
            },
            y,
        ));
    }
    out
}

struct Latch {
    id: &'static str,
    icon: Icon,
    legend: &'static str,
    on: bool,
    control: Control,
    tooltip: &'static str,
    switch: fn(bool) -> Intent,
}

impl Latch {
    fn key(&self, frame: &Frame) -> Key {
        Key::new(self.id, Kind::Latch { on: self.on })
            .flash(frame.flash(self.control))
            .icon(self.icon)
            .legend(self.legend)
            .stacked()
            .tooltip(self.tooltip)
            .on_press(frame.emit.press((self.switch)(!self.on)))
    }
}

const fn loudness_latch(sound: &SoundPage) -> Latch {
    Latch {
        id: "loudness",
        icon: Icon::Loudness,
        legend: "LOUDNESS",
        on: sound.loudness,
        control: Control::Loudness,
        tooltip: "Loudness on or off",
        switch: Intent::Loudness,
    }
}

struct ChannelRow {
    id: &'static str,
    label: &'static str,
    channel: Channel,
    level: Control,
    lamp: Control,
    icon: Icon,
    level_tooltip: &'static str,
    lamp_tooltip: &'static str,
    switch: Intent,
    gesture: fn(Gesture<Level>) -> Intent,
}

fn channel_row(frame: &Frame, row: ChannelRow, y: Pixels) -> Vec<AnyElement> {
    let dw = frame.metrics().dw - SOUND_INSET * 2.;
    let fader_w = dw - px(FADER_LEFT + LAMP_W + LAMP_GAP);
    let on = row.channel.on;
    let fader = Fader::level(row.id, fader_w, row.channel.level)
        .label(row.label)
        .disabled(!on)
        .tooltip(row.level_tooltip)
        .flash(frame.flash(row.level))
        .on_change(frame.emit.gesture(row.gesture))
        .absolute()
        .left(px(FADER_LEFT))
        .top(y);
    let lamp = Key::new(
        ElementId::Name(format!("lamp-{}", row.id).into()),
        Kind::Latch { on },
    )
    .flash(frame.flash(row.lamp))
    .icon(row.icon)
    .icon_size(px(18.))
    .tooltip(row.lamp_tooltip)
    .on_press(frame.emit.press(row.switch));
    vec![
        fader.into_any_element(),
        place(lamp, bounds(dw - px(LAMP_W), y, px(LAMP_W), FADER)).into_any_element(),
    ]
}
