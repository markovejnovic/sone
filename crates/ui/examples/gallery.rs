//! Every dial-ui component in every state on one sheet: the unit's screenshot target.
//!
//! Keys in every variant and pose, LEDs, legends, icons, the seven pictures at display and tray
//! sizes with their treatments, faders, the ruler and the printing. Poses such as hover and
//! pressed are drawn with a static flag; the blocks marked LIVE take real input:
//!
//! `DIAL_SHOT=gallery.png cargo run -p dial-ui --example gallery --features shot`
//!
//! Where `DIAL_POINTER` finds the live blocks, in window points:
//! - keys: previous (50, 820) with a tooltip, pause (164, 820), hold-to-repeat `+` (278, 820);
//! - the `LIVE TONE` fader's cap at +2: (1104, 599);
//! - the live display: numeral (1175, 666), ruler zone y 706-736 with the fill end at x 1049.
//!
//! The sheet is larger than dial's window limits, so the gallery resizes its window past them:
//! it is a sheet, not the app. `RUST_LOG=dial_ui=debug` logs the raster cache's byte total.

#![allow(
    clippy::suboptimal_flops,
    reason = "a sheet of hand-placed coordinates reads better as plain arithmetic"
)]

use std::time::Instant;

use dial_kit::{
    layout::{Content, display_layout, metrics},
    shell,
    shot::ShotPolicy,
    theme::Theme,
    vm::{Art, Gesture, PictureState},
};
use dial_ui::{
    fader::{self, Fader},
    icon::{Icon, icon},
    key::{Key, Kind, Pose, gradient},
    legend::{Caps, caps, numeral},
    picture::{Picture, drawing},
    print::{BracketAbove, TrayBracket},
    ruler::{RULER_HEIGHT, Ruler, VolumeInput},
};
use gpui::{
    AnyElement, App, AppContext as _, Bounds, Context, Div, Entity, FontWeight, Hsla, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Window, div, point, px, size,
};

/// The sheet's size in points.
const CANVAS: (f32, f32) = (1500., 940.);
/// The sheet's columns: keys, pictures, faders and printing, the small parts.
const KEYS_X: f32 = 16.;
const PICTURES_X: f32 = 336.;
const FADERS_X: f32 = 928.;
const PARTS_X: f32 = 1244.;
const PARTS_W: f32 = 240.;
/// The default window's sizes (320 x 540): column, operating key, gutter.
const COL: f32 = 68.;
const KEY: f32 = 57.;
const G: f32 = 8.;
/// The display's equalizer button and its glyph.
const GLYPH_W: f32 = 30.;
const GLYPH_H: f32 = 24.;
const GLYPH: f32 = 18.;
/// The page width at 320 x 540.
const PAGE_W: f32 = 296.;
/// A tray key at the minimum window, 300 x 480: three rooms across 276 pt, 67 tall.
const TRAY_W: f32 = (276. - 2. * G) / 3.;
const TRAY_H: f32 = 67.;
/// The tops of the live blocks, fixed so `DIAL_POINTER` scripts stay valid.
const LIVE_KEYS_Y: f32 = 792.;
const LIVE_DISPLAY_Y: f32 = 626.;
const LIVE_DISPLAY_H: f32 = 110.;

struct Gallery {
    tone: i8,
    volume: u8,
    steps: i32,
    launched: Instant,
}

/// What the live blocks show and where their input goes.
struct Live {
    this: Entity<Gallery>,
    tone: i8,
    volume: u8,
    launched: Instant,
}

impl Live {
    fn on_tone(&self) -> impl Fn(Gesture<i8>, &mut Window, &mut App) + 'static {
        let this = self.this.clone();
        move |gesture, _, cx| {
            if let Gesture::Set(tone) = gesture {
                this.update(cx, |gallery, cx| {
                    gallery.tone = tone;
                    cx.notify();
                });
            }
        }
    }

    fn on_volume(&self) -> impl Fn(Gesture<u8>, &mut Window, &mut App) + 'static {
        let this = self.this.clone();
        move |gesture, _, cx| {
            if let Gesture::Set(volume) = gesture {
                this.update(cx, |gallery, cx| {
                    gallery.volume = volume;
                    cx.notify();
                });
            }
        }
    }

    fn on_step(&self) -> impl Fn(i16, &mut Window, &mut App) + 'static {
        let this = self.this.clone();
        move |by, _, cx| {
            this.update(cx, |gallery, cx| {
                let volume = (i16::from(gallery.volume) + by).clamp(0, 100);
                gallery.volume = u8::try_from(volume).unwrap_or_default();
                cx.notify();
            });
        }
    }

    fn on_hold(&self) -> impl Fn(i16, &mut Window, &mut App) + 'static {
        let this = self.this.clone();
        move |step, _, cx| {
            this.update(cx, |gallery, cx| {
                gallery.steps += i32::from(step);
                cx.notify();
            });
        }
    }
}

impl Render for Gallery {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let live = Live {
            this: cx.entity(),
            tone: self.tone,
            volume: self.volume,
            launched: self.launched,
        };
        let status = format!(
            "LIVE tone {}, volume {}, + steps {}",
            self.tone, self.volume, self.steps
        );
        div()
            .size_full()
            .relative()
            .bg(gradient(theme.shell_top, theme.shell_bot))
            .child(note(96., 14., status, &theme))
            .children(keys(&theme, &live))
            .children(pictures(&theme))
            .children(faders(&theme, &live))
            .children(parts(&theme))
    }
}

/// A column being filled top to bottom.
struct Column {
    x: f32,
    y: f32,
    out: Vec<AnyElement>,
}

impl Column {
    fn new(x: f32, title: &str, theme: &Theme) -> Self {
        Self {
            x,
            y: 60.,
            out: vec![heading(x, 44., title, theme)],
        }
    }

    fn push(&mut self, element: impl IntoElement) {
        self.out.push(element.into_any_element());
    }

    /// A caption over the next block, leaving room for it.
    fn caption(&mut self, text: &str, theme: &Theme) {
        self.y += 10.;
        self.push(note(self.x, self.y - 14., text.to_owned(), theme));
    }
}

fn at(x: f32, y: f32) -> Div {
    div().absolute().left(px(x)).top(px(y))
}

fn heading(x: f32, y: f32, text: &str, theme: &Theme) -> AnyElement {
    at(x, y)
        .child(caps(Caps::Print, text.to_owned(), theme.print))
        .into_any_element()
}

fn note(x: f32, y: f32, text: impl Into<SharedString>, theme: &Theme) -> AnyElement {
    at(x, y)
        .text_size(px(9.5))
        .text_color(theme.ink_3)
        .child(text.into())
        .into_any_element()
}

/// A key at (x, y), w x h.
fn key(id: impl Into<SharedString>, kind: Kind, x: f32, y: f32, w: f32, h: f32) -> Key {
    Key::new(id.into(), kind)
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(w))
        .h(px(h))
}

/// Accepts a press and does nothing, so a key is live (hover, press, focus).
const fn nop(_: &mut Window, _: &mut App) {}

const fn span(n: f32) -> f32 {
    n * COL + (n - 1.) * G
}

const fn col(x0: f32, i: f32) -> f32 {
    x0 + i * (COL + G)
}

/// The display face, for pictures and rulers to sit on.
fn face(x: f32, y: f32, w: f32, h: f32, theme: &Theme) -> Div {
    at(x, y)
        .w(px(w))
        .h(px(h))
        .rounded(px(14.))
        .bg(theme.display)
}

fn keys(theme: &Theme, live: &Live) -> Vec<AnyElement> {
    let mut column = Column::new(KEYS_X, "KEYS", theme);
    operating_rows(&mut column);
    column.caption("hover, pressed, accent pressed, focus", theme);
    poses(&mut column);
    column.caption("disabled, muted latched, TV plate, disabled latch", theme);
    disabled(&mut column);
    column.caption("equalizer: rest, hover, open, disabled", theme);
    equalizers(&mut column, theme);
    home_theatre(&mut column);
    column.push(
        key("search", Kind::Accent, column.x, column.y, span(4.), KEY)
            .icon(Icon::Retry)
            .legend("SEARCH AGAIN")
            .on_press(nop),
    );
    column.y += KEY + G;
    column.caption("LIVE: hover, press, hold +", theme);
    live_keys(&mut column, live);
    column.out
}

/// The transport and volume rows of the default window.
fn operating_rows(sheet: &mut Column) {
    let (x, y) = (sheet.x, sheet.y);
    let raised = |id: &'static str, i: f32, glyph: Icon| {
        key(id, Kind::Raised, col(x, i), y, COL, KEY).icon(glyph)
    };
    sheet.push(raised("prev", 0., Icon::Prev).on_press(nop));
    sheet.push(
        key("pause", Kind::Accent, col(x, 1.), y, span(2.), KEY)
            .icon(Icon::Pause)
            .on_press(nop),
    );
    sheet.push(raised("next", 3., Icon::Next).on_press(nop));
    let y = y + KEY + G;
    let held = |id: &'static str, i: f32, glyph: Icon| {
        key(id, Kind::Raised, col(x, i), y, COL, KEY)
            .icon(glyph)
            .on_hold(|_, _, _| {})
    };
    sheet.push(held("minus", 0., Icon::Minus));
    sheet.push(mute("mute", false, false, col(x, 1.), y));
    sheet.push(held("plus", 3., Icon::Plus));
    sheet.y = y + KEY + G;
}

/// The `MUTE` latch: legend `ink` even when off, its icon lit vermilion while muted.
fn mute(id: &'static str, muted: bool, disabled: bool, x: f32, y: f32) -> Key {
    let (glyph, legend) = if muted {
        (Icon::SpeakerMute, "MUTED")
    } else {
        (Icon::Speaker, "MUTE")
    };
    key(id, Kind::Latch { on: muted }, x, y, span(2.), KEY)
        .primary()
        .icon(glyph)
        .legend(legend)
        .tooltip("Mute (M)")
        .disabled(disabled)
        .on_press(nop)
}

fn poses(sheet: &mut Column) {
    let (x, y) = (sheet.x, sheet.y);
    let posed = [
        ("pose-hover", Kind::Raised, Icon::Prev, Pose::Hover),
        ("pose-pressed", Kind::Raised, Icon::Next, Pose::Pressed),
        ("pose-accent", Kind::Accent, Icon::Play, Pose::Pressed),
        ("pose-focus", Kind::Raised, Icon::Plus, Pose::Focused),
    ];
    for ((id, kind, glyph, pose), i) in posed.into_iter().zip([0., 1., 2., 3.]) {
        sheet.push(
            key(id, kind, col(x, i), y, COL, KEY)
                .icon(glyph)
                .pose(pose)
                .on_press(nop),
        );
    }
    sheet.y += KEY + G;
}

fn disabled(sheet: &mut Column) {
    let (x, y) = (sheet.x, sheet.y);
    sheet.push(
        key("off-prev", Kind::Raised, col(x, 0.), y, COL, KEY)
            .icon(Icon::Prev)
            .disabled(true),
    );
    sheet.push(
        key("off-play", Kind::Accent, col(x, 1.), y, COL, KEY)
            .icon(Icon::Play)
            .disabled(true),
    );
    sheet.push(mute("muted", true, false, col(x, 2.), y));
    let y = y + KEY + G;
    sheet.push(
        key("plate", Kind::Plate, col(x, 0.), y, span(2.), KEY)
            .icon(Icon::Tv)
            .icon_size(px(16.))
            .legend("TV AUDIO"),
    );
    sheet.push(mute("off-mute", false, true, col(x, 2.), y));
    sheet.y = y + KEY + G;
}

/// The equalizer glyph on a strip of display: at rest, hovered, open, and disabled.
fn equalizers(sheet: &mut Column, theme: &Theme) {
    let (x, y) = (sheet.x, sheet.y);
    sheet.push(
        at(x, y)
            .w(px(span(4.)))
            .h(px(GLYPH_H + 12.))
            .rounded(px(10.))
            .bg(theme.display),
    );
    let glyph = |id: &'static str, i: f32, open: bool| {
        key(
            id,
            Kind::Glyph { open },
            col(x, i) + 20.,
            y + 6.,
            GLYPH_W,
            GLYPH_H,
        )
        .icon(if open {
            Icon::EqualizerTracks
        } else {
            Icon::Equalizer
        })
        .icon_size(px(GLYPH))
        .on_press(nop)
    };
    sheet.push(glyph("eq-rest", 0., false));
    sheet.push(glyph("eq-hover", 1., false).pose(Pose::Hover));
    sheet.push(
        glyph("eq-open", 2., true).child(
            icon(Icon::EqualizerCaps, px(GLYPH), theme.led_ring)
                .absolute()
                .left(px((GLYPH_W - GLYPH) / 2.))
                .top(px((GLYPH_H - GLYPH) / 2.)),
        ),
    );
    sheet.push(glyph("eq-off", 3., false).disabled(true));
    sheet.y += GLYPH_H + 12. + 30.;
}

/// Loudness, Night and Speech under the printed `HOME THEATRE` bracket.
fn home_theatre(sheet: &mut Column) {
    let w = (span(4.) - 2. * G) / 3.;
    let (x, y, h) = (sheet.x, sheet.y, 53.);
    let latches = [
        ("ht-loudness", Icon::Loudness, "LOUDNESS", true),
        ("ht-night", Icon::Moon, "NIGHT", true),
        ("ht-speech", Icon::Speech, "SPEECH", false),
    ];
    for ((id, glyph, legend, on), i) in latches.into_iter().zip([0., 1., 2.]) {
        sheet.push(
            key(id, Kind::Latch { on }, x + i * (w + G), y, w, h)
                .icon(glyph)
                .legend(legend)
                .stacked()
                .on_press(nop),
        );
    }
    sheet.push(BracketAbove::new(
        "HOME THEATRE",
        px(x + w + G),
        px(x + span(4.)),
        px(y),
    ));
    sheet.y += h + G;
}

fn live_keys(sheet: &mut Column, live: &Live) {
    let (x, y) = (sheet.x, LIVE_KEYS_Y);
    sheet.push(
        key("live-prev", Kind::Raised, col(x, 0.), y, COL, KEY)
            .icon(Icon::Prev)
            .tooltip("Previous (,)")
            .on_press(nop),
    );
    sheet.push(
        key("live-pause", Kind::Accent, col(x, 1.), y, span(2.), KEY)
            .icon(Icon::Pause)
            .on_press(nop),
    );
    sheet.push(
        key("live-plus", Kind::Raised, col(x, 3.), y, COL, KEY)
            .icon(Icon::Plus)
            .tooltip("Volume up (↑)")
            .on_hold(live.on_hold()),
    );
    sheet.y = y + KEY + G;
}

fn pictures(theme: &Theme) -> Vec<AnyElement> {
    let title = "PICTURES AT DISPLAY SIZE (320 X 540), PLAYING 40";
    let mut column = Column::new(PICTURES_X, title, theme);
    display_sizes(&mut column, theme);
    let states = "PLAYING 40, PLAYING 100, MUTED, PAUSED, OFFLINE, GROUPED";
    column.push(heading(column.x, column.y - 4., states, theme));
    column.y += 12.;
    treatments(&mut column, theme);
    let tray_title = "TRAY KEYS AT 300 X 480 (86.7 X 67)";
    column.push(heading(column.x, column.y, tray_title, theme));
    column.y += 16.;
    tray(&mut column, theme);
    column.out
}

/// Each drawing where the full display at 320 x 540 puts it, on a display-coloured cell.
fn display_sizes(sheet: &mut Column, theme: &Theme) {
    const PAD: f32 = 10.;
    let m = metrics(size(px(320.), px(540.)));
    let rows: [&[Art]; 2] = [
        &[Art::Playbar, Art::FivePair, Art::Five],
        &[Art::OneSl, Art::Play1, Art::Sub, Art::Generic],
    ];
    for row in rows {
        let mut x = sheet.x;
        let mut tallest = 0f32;
        for &art in row {
            let display = display_layout(m.dw, m.display, drawing(art), None, Content::Level);
            let visible = display.art.visible.size;
            let (w, h) = (f32::from(visible.width), f32::from(visible.height));
            let picture = Picture::place(
                SharedString::from(format!("display-{}", art.stem())),
                art,
                display.art.square,
                point(px(PAD), px(PAD)),
            )
            .state(PictureState::Playing { volume: 40 });
            sheet.push(face(x, sheet.y, w + 2. * PAD, h + 2. * PAD, theme).child(picture));
            let label = format!("{} S {:.0}", art.stem(), f32::from(display.art.square));
            sheet.push(note(x, sheet.y + h + 2. * PAD + 2., label, theme));
            x += w + 2. * PAD + 12.;
            tallest = tallest.max(h + 2. * PAD);
        }
        sheet.y += tallest + 20.;
    }
}

/// The Living Room's Playbar at its display size in every state.
fn treatments(sheet: &mut Column, theme: &Theme) {
    let m = metrics(size(px(320.), px(540.)));
    let playbar = display_layout(m.dw, m.display, drawing(Art::Playbar), None, Content::Level).art;
    let visible = playbar.visible.size;
    let (w, h) = (
        f32::from(visible.width) + 24.,
        f32::from(visible.height) + 40.,
    );
    let states = [
        ("state-40", PictureState::Playing { volume: 40 }, None),
        ("state-100", PictureState::Playing { volume: 100 }, None),
        ("state-muted", PictureState::Muted, None),
        ("state-paused", PictureState::Paused, None),
        ("state-offline", PictureState::Offline, None),
        (
            "state-grouped",
            PictureState::Playing { volume: 32 },
            Some(Art::OneSl),
        ),
    ];
    let cells = [(0., 0.), (1., 0.), (2., 0.), (0., 1.), (1., 1.), (2., 1.)];
    for ((id, state, member), (across, down)) in states.into_iter().zip(cells) {
        let picture = Picture::place(id, Art::Playbar, playbar.square, point(px(12.), px(28.)))
            .state(state)
            .member(member);
        let (left, top) = (sheet.x + across * (w + 12.), sheet.y + down * (h + 12.));
        sheet.push(face(left, top, w, h, theme).child(picture));
    }
    sheet.y += 2. * (h + 12.) + 6.;
}

/// One room in the tray.
struct Room {
    id: &'static str,
    art: Art,
    name: &'static str,
    kind: Kind,
    picture: PictureState,
}

/// Every drawing in a tray key at the minimum window, playing (glowing), stepped back, muted
/// and offline, with selection, a ghost, a long name and the group bracket.
fn tray(sheet: &mut Column, theme: &Theme) {
    let room = |id, art, name, kind, picture| Room {
        id,
        art,
        name,
        kind,
        picture,
    };
    let (playing, quiet, paused) = (
        PictureState::Playing { volume: 70 },
        PictureState::Playing { volume: 15 },
        PictureState::Paused,
    );
    let rooms = [
        room(
            "room-bedroom",
            Art::FivePair,
            "Bedroom",
            Kind::Raised,
            paused,
        ),
        room("room-kitchen", Art::OneSl, "Kitchen", Kind::Raised, quiet),
        room(
            "room-living",
            Art::Playbar,
            "Living Room",
            Kind::Selected,
            playing,
        ),
        room("room-study", Art::Five, "Study", Kind::Raised, paused),
        room(
            "room-bath",
            Art::Play1,
            "Bathroom",
            Kind::Raised,
            PictureState::Muted,
        ),
        room("room-basement", Art::Sub, "Basement", Kind::Raised, paused),
        room(
            "room-garage",
            Art::Generic,
            "Garage",
            Kind::Selected,
            PictureState::Offline,
        ),
        room("room-ghost", Art::Generic, "", Kind::Ghost, paused),
        room(
            "room-guest",
            Art::FivePair,
            "Guest Bedroom",
            Kind::Raised,
            playing,
        ),
    ];
    let mut slot = (0., 0.);
    for room in rooms {
        let (x, y) = (
            sheet.x + slot.0 * (TRAY_W + G),
            sheet.y + slot.1 * (TRAY_H + 24.),
        );
        sheet.push(room_key(&room, x, y, theme));
        slot = if slot.0 >= 2. {
            (0., slot.1 + 1.)
        } else {
            (slot.0 + 1., slot.1)
        };
    }
    sheet.push(TrayBracket::new(
        px(sheet.x + TRAY_W + G),
        px(sheet.x + 3. * TRAY_W + 2. * G),
        px(sheet.y + TRAY_H),
    ));
}

/// A room key as design.md 5.4 lays it out: the picture fitted to `(w - 18) x (h - 32)` at
/// (9, 9) with its square capped at 128, the name 11 / 13 at bottom 8.
fn room_key(room: &Room, x: f32, y: f32, theme: &Theme) -> AnyElement {
    if room.kind == Kind::Ghost {
        return key(room.id, room.kind, x, y, TRAY_W, TRAY_H).into_any_element();
    }
    let area = Bounds::new(
        point(px(9.), px(9.)),
        size(px(TRAY_W - 18.), px(TRAY_H - 32.)),
    );
    let picture = Picture::fit(
        format!("{}-picture", room.id),
        room.art,
        area,
        Some(px(128.)),
    );
    let picture = picture.state(room.picture);
    let offline = room.picture == PictureState::Offline;
    let ink = match (offline, room.kind) {
        (true, _) => theme.ink_3,
        (false, Kind::Selected) => theme.ink,
        (false, _) => theme.ink_2,
    };
    key(room.id, room.kind, x, y, TRAY_W, TRAY_H)
        .flex_col()
        .justify_end()
        .pb(px(8.))
        .on_press(nop)
        .child(picture)
        .child(
            div()
                .max_w(px(TRAY_W * 0.92))
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .text_size(px(11.))
                .line_height(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(ink)
                .child(room.name),
        )
        .into_any_element()
}

fn faders(theme: &Theme, live: &Live) -> Vec<AnyElement> {
    let mut column = Column::new(FADERS_X, "FADERS AND PRINTING", theme);
    sound_page(&mut column, live);
    let caption = "LIVE: fader, display (scroll, ruler drag and click, numeral drag)";
    column.caption(caption, theme);
    live_display(&mut column, theme, live);
    column.out
}

/// A page row at (x, y): sections and faders are positioned like any other element.
fn row<E: gpui::Styled>(element: E, x: f32, y: f32) -> E {
    element.absolute().left(px(x)).top(px(y))
}

/// Tone, the surround and sub channel rows, and balance, as on the Sound page.
fn sound_page(sheet: &mut Column, live: &Live) {
    let (x, half) = (sheet.x, span(2.) - 6.);
    let bass = Fader::tone("bass", px(half), live.tone)
        .label("BASS")
        .tooltip("Bass")
        .on_change(live.on_tone());
    sheet.push(row(bass, x, sheet.y));
    let treble = Fader::tone("treble", px(half), 0)
        .label("TREBLE")
        .flash(Some(live.launched));
    sheet.push(row(treble, x + span(2.) + G + 6., sheet.y));
    sheet.y += 40. + 22.;
    channel_row(sheet, Channel::Surround, live);
    sheet.y += 40. + 14.;
    channel_row(sheet, Channel::Sub, live);
    sheet.y += 40. + 14.;
    let balance = Fader::balance("balance", px(PAGE_W - 24.), 0).label("BALANCE");
    sheet.push(row(balance, x + 12., sheet.y));
    sheet.y += 40. + 14.;
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Channel {
    Surround,
    Sub,
}

/// A satellite's picture box, its level and its lamp key (design.md 5.7); the sub is off and
/// its lamp flashes for a failed write.
fn channel_row(sheet: &mut Column, channel: Channel, live: &Live) {
    let (x, y) = (sheet.x, sheet.y);
    let fader_w = px(PAGE_W - 48. - 44. - 12.);
    let lamp = |id: &'static str, on: bool, glyph: Icon| {
        key(id, Kind::Latch { on }, x + PAGE_W - 44., y, 44., 40.)
            .icon(glyph)
            .icon_size(px(18.))
            .on_press(nop)
    };
    let fit = |id: &'static str, art, dx, dy, w, h| {
        let area = Bounds::new(point(px(x + dx), px(y + dy)), size(px(w), px(h)));
        Picture::fit(id, art, area, None)
    };
    match channel {
        Channel::Surround => {
            sheet.push(fit("surround-a", Art::Play1, 0., 6., 22., 30.));
            sheet.push(fit("surround-b", Art::Play1, 18., 9., 22., 30.));
            let level = Fader::level("surround", fader_w, 3).label("SURROUND LEVEL");
            sheet.push(row(level, x + 48., y));
            sheet.push(lamp("lamp-surround", true, Icon::Surround).tooltip("Surround on or off"));
        }
        Channel::Sub => {
            sheet.push(fit("sub", Art::Sub, 2., 5., 36., 32.));
            let level = Fader::level("sub-level", fader_w, -3)
                .label("SUB LEVEL")
                .disabled(true);
            sheet.push(row(level, x + 48., y));
            sheet.push(lamp("lamp-sub", false, Icon::Sub).flash(Some(live.launched)));
        }
    }
}

/// A live fader, and a small display whose numeral, ruler and scroll drive the volume.
fn live_display(sheet: &mut Column, theme: &Theme, live: &Live) {
    let x = sheet.x;
    let fader = Fader::tone("live-tone", px(PAGE_W), live.tone)
        .label("LIVE TONE")
        .on_change(live.on_tone());
    sheet.push(row(fader, x, sheet.y));
    let (y, h) = (LIVE_DISPLAY_Y, LIVE_DISPLAY_H);
    let track = Bounds::new(point(px(14.), px(h - 26.)), size(px(PAGE_W - 28.), px(4.)));
    let numeral_box = Bounds::new(
        point(px(PAGE_W - 14. - 70.), px(12.)),
        size(px(70.), px(56.)),
    );
    let volume = numeral(
        live.volume.to_string(),
        px(56.),
        FontWeight::LIGHT,
        theme.ink,
    );
    let ruler = Ruler::new("live-ruler", track.size.width, Some(live.volume));
    let input = VolumeInput::new("live-input", Some(live.volume))
        .track(track)
        .numeral(numeral_box)
        .on_volume(live.on_volume())
        .on_step(live.on_step());
    sheet.push(
        face(x, y, PAGE_W, h, theme)
            .child(volume.absolute().right(px(14.)).top(px(12.)))
            .child(
                ruler
                    .absolute()
                    .left(track.origin.x)
                    .top(track.origin.y)
                    .h(RULER_HEIGHT),
            )
            .child(input),
    );
    sheet.y = y + h + G;
}

fn parts(theme: &Theme) -> Vec<AnyElement> {
    let mut column = Column::new(PARTS_X, "LEGENDS, RULER, ICONS", theme);
    legends(&mut column, theme);
    rulers(&mut column, theme);
    icons(&mut column, theme);
    column.out
}

/// One line per tracked role, then the Light numerals.
fn legends(sheet: &mut Column, theme: &Theme) {
    let roles: [(&str, Caps, Hsla); 6] = [
        ("LOUDNESS", Caps::KeyLong, theme.ink_2),
        ("SURROUND LEVEL", Caps::Fader, theme.ink_2),
        ("GROUP VOLUME", Caps::Caption, theme.ink_2),
        ("SPOTIFY", Caps::Tag, theme.ink_2),
        ("HOME THEATRE", Caps::Print, theme.print),
        ("MUTE", Caps::Key, theme.ink),
    ];
    for (text, role, colour) in roles {
        sheet.push(at(sheet.x, sheet.y).child(caps(role, text, colour)));
        sheet.push(note(sheet.x + 176., sheet.y, format!("{role:?}"), theme));
        sheet.y += 16.;
    }
    let forty = numeral("40", px(77.), FontWeight::LIGHT, theme.ink);
    let hundred = numeral("100", px(62.), FontWeight::LIGHT, theme.ink_3);
    sheet.push(at(sheet.x, sheet.y + 4.).child(forty));
    sheet.push(at(sheet.x + 120., sheet.y + 4.).child(hundred));
    sheet.y += 92.;
}

/// The ruler playing 40, muted, and while typing (no fill, no knob).
fn rulers(sheet: &mut Column, theme: &Theme) {
    let w = px(PARTS_W - 46.);
    let ruler = |id: &'static str, value: u8, top: f32| {
        Ruler::new(id, w, Some(value))
            .absolute()
            .left(px(23.))
            .top(px(top))
    };
    sheet.push(
        face(sheet.x, sheet.y, PARTS_W, 100., theme)
            .child(ruler("ruler-40", 40, 16.))
            .child(ruler("ruler-muted", 40, 48.).muted(true))
            .child(ruler("ruler-typing", 40, 80.).hide_fill(true)),
    );
    sheet.y += 114.;
}

/// Every icon at 22 pt in `ink`.
fn icons(sheet: &mut Column, theme: &Theme) {
    let mut slot = (0., 0.);
    for glyph in Icon::ALL {
        let glyph = icon(glyph, px(22.), theme.ink);
        sheet.push(at(sheet.x + slot.0 * 40., sheet.y + slot.1 * 34.).child(glyph));
        slot = if slot.0 >= 5. {
            (0., slot.1 + 1.)
        } else {
            (slot.0 + 1., slot.1)
        };
    }
}

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    gpui_platform::application().run(|cx: &mut App| {
        fader::bind_keys(cx);
        // The sheet reaches no speaker, so its `DIAL_POINTER` scripts may press its keys.
        cx.set_global(ShotPolicy::FIXTURE);
        shell::open(cx, shell::Options::from_env(), |window, cx| {
            // A sheet, not the app: grow past dial's window limits so everything fits.
            window.resize(size(px(CANVAS.0), px(CANVAS.1)));
            cx.new(|_| Gallery {
                tone: 2,
                volume: 40,
                steps: 0,
                launched: Instant::now(),
            })
            .into()
        });
    });
}
