#![allow(
    clippy::suboptimal_flops,
    reason = "the sums read as the design writes them, and points need no last bit"
)]

use bitflags::bitflags;
use gpui::{Bounds, Pixels, Point, Size, point, size};
pub use sone_art::ArtBounds;

use crate::vm::{Art, Current, Page};

#[cfg(any(target_os = "android", test))]
mod android;
#[cfg(target_os = "android")]
pub use android::inline_sound;

const MARGIN_PT: f64 = 12.;
const GUTTER_PT: f64 = 8.;
const IOS_KEY: f64 = 44.;
const TITLE_PT: f64 = if cfg!(target_os = "ios") {
    IOS_KEY
} else {
    38.
};
const DISPLAY_GAP_PT: f64 = 10.;
const TRAY_GAP_PT: f64 = 12.;
const DISPLAY_MIN_PT: f64 = 172.;
pub const MOBILE: bool = cfg!(any(target_os = "android", target_os = "ios"));
const FADER_PT: f64 = if MOBILE { 50. } else { 40. };
/// The strip a room's tile keeps for its volume.
const STRIP_PT: f64 = if MOBILE { 32. } else { 24. };
const BRACKET_ROW_PT: f64 = 22.;
const BALANCE_PAD_PT: f64 = 6.;
const CAPTION_PT: f64 = 92.;
const VIEWBOX: f64 = sone_art::VIEWBOX as f64;

pub const MARGIN: Pixels = pt(MARGIN_PT);
pub const GUTTER: Pixels = pt(GUTTER_PT);
pub const TITLE_STRIP: Pixels = pt(TITLE_PT);
pub const DISPLAY_GAP: Pixels = pt(DISPLAY_GAP_PT);
pub const TRAY_GAP: Pixels = pt(TRAY_GAP_PT);
pub const DISPLAY_MIN: Pixels = pt(DISPLAY_MIN_PT);
pub const FADER: Pixels = pt(FADER_PT);
pub const TILE_STRIP: Pixels = pt(STRIP_PT);
/// Only this strip at the top of a card starts a room drag.
pub const ROOM_GRIP: Pixels = pt(if MOBILE { 36. } else { 28. });
pub const BRACKET_ROW_GAP: Pixels = pt(BRACKET_ROW_PT);
pub const BALANCE_PAD: Pixels = pt(BALANCE_PAD_PT);
pub const CAPTION_BOX: Pixels = pt(CAPTION_PT);
const INSET_PT: f64 = 14.;
pub const SOUND_INSET: Pixels = pt(if MOBILE { INSET_PT } else { 0. });
const READOUT_INSET: f64 = INSET_PT + 8.;
pub const KNOB_WIDTH: f32 = if MOBILE { 26. } else { 18. };
pub const KNOB_RADIUS: f32 = if MOBILE { 8. } else { 6. };
const KNOB_HALF: f64 = KNOB_WIDTH as f64 / 2.;
const RULER_PT: f64 = if MOBILE { 18. } else { 14. };
const RULER_GAP: f64 = if MOBILE { 19. } else { 13. };
pub const TRACK_HEIGHT: f32 = if MOBILE { 6. } else { 4. };
pub const RULER_HEIGHT: Pixels = pt(RULER_PT);
pub const EQUALIZER_GLYPH: Pixels = pt(EQ_GLYPH);
const EQ_GLYPH: f64 = 18.;
const EQ_W: f64 = 30.;
const EQ_H: f64 = 24.;
const EQ_PAD: f64 = (EQ_W - EQ_GLYPH) / 2.;
const EQ_GAP: f64 = 12.;
const ROW_MID: f64 = 20.;
const LIGHTS_X: f64 = 14.;
const BUTTON: f64 = 24.;
const BUTTON_GLYPH_PT: f64 = 16.;
const BUTTON_PAD: f64 = (BUTTON - BUTTON_GLYPH_PT) / 2.;
pub const BUTTON_GLYPH: Pixels = pt(BUTTON_GLYPH_PT);
const EQ_INK_INSET: f64 = EQ_GLYPH / 24.;
const HEADER_H: f64 = 18.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    pub window: Size<Pixels>,
    pub col: Pixels,
    pub dw: Pixels,
    pub key: Pixels,
    pub tray: Pixels,
    pub display: Pixels,
}

#[must_use]
pub fn metrics(window: Size<Pixels>) -> Metrics {
    let (w, h) = (f64::from(window.width), f64::from(window.height));
    let col = (w - 2. * MARGIN_PT - 3. * GUTTER_PT) / 4.;
    let dw = w - 2. * MARGIN_PT;
    let rows = Rows {
        key: clamp((0.84 * col).round(), KEY_MIN, 60.),
        tray: nominal_tray(col),
    };
    let rows = rows.shrunk(DISPLAY_MIN_PT - (h - rows.chrome()), KeyShare::Half);
    let rows = rows.grown(h - rows.chrome() - display_max(dw));
    Metrics {
        window,
        col: pt(col),
        dw: pt(dw),
        key: pt(rows.key),
        tray: pt(rows.tray),
        display: pt(h - rows.chrome()),
    }
}

fn nominal_tray(col: f64) -> f64 {
    clamp((1.06 * col).round(), TRAY_MIN, 82.)
}

/// How many room tiles stand abreast: every room shows, in as few rows as three or four abreast
/// allow, and as wide as that leaves them.
#[must_use]
pub const fn tile_columns(rooms: usize) -> usize {
    match rooms {
        0 => 3,
        1..=4 => rooms,
        _ if rooms.div_ceil(3) == rooms.div_ceil(4) => 3,
        _ => 4,
    }
}

#[must_use]
pub const fn tile_rows(rooms: usize) -> usize {
    match rooms {
        0 => 1,
        _ => rooms.div_ceil(tile_columns(rooms)),
    }
}

/// The height the room tiles need, which goes by how many rooms there are and nothing else, so that
/// selecting or grouping one never changes the window.
///
/// Reserve the same space for linked and separate rooms. Additional rows share
/// the spare headroom, so opening a large system doesn't squeeze out the display.
fn room_section(col: f64, rooms: usize) -> f64 {
    let row = nominal_tray(col) + STRIP_PT;
    if rooms < 2 {
        return row;
    }
    count(tile_rows(rooms)) * row + if MOBILE { 36. } else { 25. }
}

/// The height the rooms add to a window. It depends on the width alone, not on the height, so that
/// the window grows by exactly what the tray does.
#[must_use]
pub fn tile_extra(width: Pixels, rooms: usize) -> Pixels {
    let col = (f64::from(width) - 2. * MARGIN_PT - 3. * GUTTER_PT) / 4.;
    pt(room_section(col, rooms) - nominal_tray(col))
}

/// `metrics` of a window grown by `tile_extra`: the tray holds every row of tiles, and the rest
/// is as it would be without them.
#[must_use]
pub fn tiled_metrics(window: Size<Pixels>, rooms: usize) -> Metrics {
    let below = size(
        window.width,
        window.height - tile_extra(window.width, rooms),
    );
    with_tiles(metrics(below), window, rooms)
}

/// `m`, with its one tray made into the rows of tiles, in `window`.
#[must_use]
pub fn with_tiles(m: Metrics, window: Size<Pixels>, rooms: usize) -> Metrics {
    let tray = f64::from(m.tray) + f64::from(tile_extra(window.width, rooms));
    let chrome = Rows {
        key: f64::from(m.key),
        tray,
    }
    .chrome();
    Metrics {
        window,
        tray: pt(tray),
        display: pt(f64::from(window.height) - chrome),
        ..m
    }
}

fn display_max(dw: f64) -> f64 {
    (0.8 * dw).round()
}

const KEY_MIN: f64 = 48.;
const KEY_MAX: f64 = 68.;
const TRAY_MIN: f64 = 64.;
const TRAY_MAX: f64 = 96.;

/// The heights of the two rows of keys, which give and take room as the display needs it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Rows {
    key: f64,
    tray: f64,
}

/// How much of a shortage the transport keys take before the tray gives way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeyShare {
    Half,
    All,
}

impl Rows {
    /// Everything in the window but the display.
    fn chrome(self) -> f64 {
        TITLE_PT + DISPLAY_GAP_PT + self.tray + TRAY_GAP_PT + self.key + MARGIN_PT
    }

    fn shrunk(self, need: f64, share: KeyShare) -> Self {
        if need <= 0. {
            return self;
        }
        let wanted = match share {
            KeyShare::Half => need / 2.,
            KeyShare::All => need,
        };
        let key = (self.key - wanted.ceil()).max(KEY_MIN);
        let left = need - (self.key - key);
        Self {
            key,
            tray: (self.tray - left.max(0.)).max(TRAY_MIN),
        }
    }

    fn grown(self, extra: f64) -> Self {
        if extra <= 0. {
            return self;
        }
        let tray = (self.tray + (0.4 * extra).round()).min(TRAY_MAX);
        let left = extra - (tray - self.tray);
        Self {
            key: (self.key + left.floor()).min(KEY_MAX),
            tray,
        }
    }
}

impl Metrics {
    #[must_use]
    pub fn display_max(&self) -> Pixels {
        pt(display_max(f64::from(self.dw)))
    }

    #[must_use]
    pub fn col_x(&self, i: usize) -> Pixels {
        pt(MARGIN_PT + count(i) * (f64::from(self.col) + GUTTER_PT))
    }

    #[must_use]
    pub fn span(&self, n: usize) -> Pixels {
        pt(count(n) * f64::from(self.col) + count(n.saturating_sub(1)) * GUTTER_PT)
    }

    #[must_use]
    pub fn tray_y(&self) -> Pixels {
        TITLE_STRIP + self.display + DISPLAY_GAP
    }

    #[must_use]
    pub fn transport_y(&self) -> Pixels {
        self.tray_y() + self.tray + TRAY_GAP
    }
}

bitflags! {
    /// The rows a Sound page has besides tone and loudness.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub struct PageShape: u8 {
        const HOME_THEATRE = 1;
        const BALANCE = 1 << 1;
        const SUB = 1 << 2;
    }
}

impl PageShape {
    #[must_use]
    pub fn of(current: &Current, page: Page) -> Option<Self> {
        let sound = match page {
            Page::Keypad => return None,
            Page::Sound => &current.sound,
        };
        let mut shape = Self::empty();
        shape.set(Self::HOME_THEATRE, sound.home_theatre.is_some());
        shape.set(Self::BALANCE, sound.balance.is_some());
        shape.set(Self::SUB, sound.sub.is_some());
        Some(shape)
    }
}

const ROW_GAP: f64 = 14.;
const ROW_GAP_COMPACT: f64 = 10.;
const LATCH_COMPACT: f64 = 44.;
const GAP_MIN: f64 = 6.;
const PAGE_TOP: f64 = 4.;
const PAGE_BOTTOM: f64 = 14.;

fn need_pt(shape: PageShape, gap: f64, latch: f64) -> f64 {
    // The latches sit under the home theatre's bracket, or where it would be, so that Loudness
    // keeps its place from room to room.
    let surround = if shape.contains(PageShape::HOME_THEATRE) {
        gap + FADER_PT
    } else {
        0.
    };
    let latches = BRACKET_ROW_PT + latch + surround;
    let balance = if shape.contains(PageShape::BALANCE) {
        gap + BALANCE_PAD_PT + FADER_PT
    } else {
        0.
    };
    let sub = if shape.contains(PageShape::SUB) {
        gap + FADER_PT
    } else {
        0.
    };
    FADER_PT + latches + balance + sub
}

/// The gaps that give way on a short window: one before each row that follows the latches.
fn gap_count(shape: PageShape) -> f64 {
    // Never none, as the shortfall is divided among them.
    f64::from(shape.bits().count_ones().max(1))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageLayout {
    pub metrics: Metrics,
    pub gap: Pixels,
    pub latch_key: Pixels,
    pub need: Pixels,
    pub page_y: Pixels,
    pub page_h: Pixels,
}

#[must_use]
pub fn page_layout(m: &Metrics, shape: PageShape) -> PageLayout {
    let anchor = if cfg!(target_os = "android") {
        Anchor::Bottom
    } else {
        Anchor::Top
    };
    position_page(m, shape, anchor)
}

/// Where a page sits in the room its display leaves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Anchor {
    /// Under the title, so that a control stays put from room to room.
    Top,
    Bottom,
}

fn position_page(m: &Metrics, shape: PageShape, anchor: Anchor) -> PageLayout {
    let room = f64::from(m.display) - PAGE_TOP - PAGE_BOTTOM;
    let regular_latch = clamp(f64::from(m.key) - 4., 46., 60.);
    let (gap, latch) = if need_pt(shape, ROW_GAP, regular_latch) <= room {
        (ROW_GAP, regular_latch)
    } else {
        let short = need_pt(shape, ROW_GAP_COMPACT, LATCH_COMPACT) - room;
        let gaps = gap_count(shape);
        let gap = if short > 0. {
            (ROW_GAP_COMPACT - short / gaps).max(GAP_MIN)
        } else {
            ROW_GAP_COMPACT
        };
        (gap, LATCH_COMPACT)
    };
    let need = need_pt(shape, gap, latch);
    let rows = Rows {
        key: f64::from(m.key),
        tray: f64::from(m.tray),
    }
    .shrunk(need - room, KeyShare::All);
    let display = f64::from(m.window.height) - rows.chrome();
    let offset = match anchor {
        Anchor::Top => PAGE_TOP,
        Anchor::Bottom => display - need - PAGE_BOTTOM,
    };
    PageLayout {
        metrics: Metrics {
            key: pt(rows.key),
            tray: pt(rows.tray),
            display: pt(display),
            ..*m
        },
        gap: pt(gap),
        latch_key: pt(latch),
        need: pt(need),
        page_y: pt(TITLE_PT + clamp(offset, PAGE_TOP, display - need - PAGE_BOTTOM)),
        page_h: pt(need),
    }
}

fn width_ratio(bounds: ArtBounds) -> f64 {
    f64::from(bounds.width()).max(1.) / VIEWBOX
}

fn height_ratio(bounds: ArtBounds) -> f64 {
    f64::from(bounds.height()).max(1.) / VIEWBOX
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drawing {
    pub art: Art,
    pub bounds: ArtBounds,
}

impl From<Art> for Drawing {
    fn from(art: Art) -> Self {
        Self {
            art,
            bounds: art.file().bounds,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub square: Pixels,
    pub origin: Point<Pixels>,
    pub visible: Bounds<Pixels>,
}

#[must_use]
pub fn place(bounds: ArtBounds, square: Pixels, visible_at: Point<Pixels>) -> Placement {
    place_pt(
        bounds,
        f64::from(square),
        (f64::from(visible_at.x), f64::from(visible_at.y)),
    )
}

fn place_pt(bounds: ArtBounds, square: f64, (x, y): (f64, f64)) -> Placement {
    let k = square / VIEWBOX;
    Placement {
        square: pt(square),
        origin: point(
            pt(x - f64::from(bounds.x0) * k),
            pt(y - f64::from(bounds.y0) * k),
        ),
        visible: bounds_at(
            x,
            y,
            width_ratio(bounds) * square,
            height_ratio(bounds) * square,
        ),
    }
}

#[must_use]
pub fn fit(bounds: ArtBounds, area: Bounds<Pixels>, cap: Option<Pixels>) -> Placement {
    let (w, h) = (f64::from(area.size.width), f64::from(area.size.height));
    let square = (w / width_ratio(bounds))
        .min(h / height_ratio(bounds))
        .min(cap.map_or(f64::INFINITY, f64::from));
    place_pt(
        bounds,
        square,
        (
            f64::from(area.origin.x) + (w - width_ratio(bounds) * square) / 2.,
            f64::from(area.origin.y) + (h - height_ratio(bounds) * square) / 2.,
        ),
    )
}

#[must_use]
pub fn behind(leader: &Placement, member: ArtBounds) -> Placement {
    let square = 0.52 * f64::from(leader.square);
    let visible = leader.visible;
    let (w, h) = (
        f64::from(visible.size.width),
        f64::from(visible.size.height),
    );
    let lift = 14f64.min(0.35 * h);
    place_pt(
        member,
        square,
        (
            f64::from(visible.origin.x) + 0.58 * w,
            f64::from(visible.bottom()) - height_ratio(member) * square - lift,
        ),
    )
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Numeral {
    #[cfg(any(target_os = "android", test))]
    pub centered: bool,
    pub size: Pixels,
    pub hundred: Pixels,
    pub width: Pixels,
    pub right: Pixels,
    pub top: Pixels,
    pub caption_top: Pixels,
}

/// The display of a room: its picture beside its volume, over what is playing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LevelLayout {
    pub body: Body,
    pub art: Placement,
    pub numeral: Numeral,
    pub line: Bounds<Pixels>,
    pub ruler: Bounds<Pixels>,
    pub tone: Option<Bounds<Pixels>>,
    pub mute: Bounds<Pixels>,
}

/// The display with no room to show: a picture beside a message.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MessageLayout {
    pub art: Placement,
    pub column: Bounds<Pixels>,
}

/// The height the picture and what is beside it share.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    pub top: Pixels,
    pub height: Pixels,
}

const BODY_TOP: f64 = 10.;
const FOOTER_BOTTOM: f64 = 12.;
const LINE_H: f64 = 17.;
const BODY_TO_FOOTER: f64 = 6.;
const MESSAGE_BOTTOM: f64 = 18.;
const MESSAGE_GAP: f64 = 16.;
const ART_MIN: f64 = 64.;
const ART_MAX: f64 = 224.;
const ART_LOWERED: f64 = 2.;

fn art_beside(dw: f64, body: f64, beside: f64, drawing: Drawing) -> Placement {
    let bounds = drawing.bounds;
    let square = clamp(
        ((dw - 2. * READOUT_INSET - beside - INSET_PT) / width_ratio(bounds))
            .min((body - 2.) / height_ratio(bounds)),
        ART_MIN,
        ART_MAX,
    );
    let low = if drawing.art.sits_low() {
        ART_LOWERED
    } else {
        0.
    };
    let top = BODY_TOP + (body - height_ratio(bounds) * square) / 2. + low;
    place_pt(bounds, square, (READOUT_INSET, top))
}

#[must_use]
pub fn level_layout(dw: Pixels, height: Pixels, drawing: Drawing) -> LevelLayout {
    let (dw, d) = (f64::from(dw), f64::from(height));
    let footer_top = d - FOOTER_BOTTOM - (LINE_H + RULER_GAP + RULER_PT);
    let body = footer_top - BODY_TO_FOOTER - BODY_TOP;
    let n = clamp((0.56 * body).min(0.26 * dw), 44., 96.).round();
    let width = (1.22 * n).round();
    let top = BODY_TOP + (body - 0.86 * n - INSET_PT) / 2.;
    let ruler_y = footer_top + LINE_H + RULER_GAP;
    let mid = ruler_y + f64::from(TRACK_HEIGHT) / 2.;
    // The Mac has a settings key in the title strip. Put sound opposite mute
    // and leave a gap to the volume thumb even at the two ends of its travel.
    let (tone, mute, left, right) = if cfg!(target_os = "macos") {
        let side = 44.;
        let edge = INSET_PT + EQ_GLYPH / 2. - side / 2.;
        let key = |x| bounds_at(x, mid - side / 2., side, side);
        let inset = edge + side + GUTTER_PT + KNOB_HALF;
        (Some(key(edge)), key(dw - edge - side), inset, dw - inset)
    } else {
        let mute = bounds_at(dw - INSET_PT + EQ_PAD - EQ_W, mid - EQ_H / 2., EQ_W, EQ_H);
        let left = INSET_PT + KNOB_HALF;
        (None, mute, left, dw - left - EQ_GLYPH - EQ_GAP)
    };
    let layout = LevelLayout {
        body: Body {
            top: pt(BODY_TOP),
            height: pt(body),
        },
        art: art_beside(dw, body, width.max(CAPTION_PT), drawing),
        numeral: Numeral {
            #[cfg(any(target_os = "android", test))]
            centered: false,
            size: pt(n),
            hundred: pt((0.8 * n).round()),
            width: pt(width),
            right: pt(dw - READOUT_INSET),
            top: pt(top),
            caption_top: pt(top + n + 2.),
        },
        line: bounds_at(INSET_PT, footer_top, dw - 2. * INSET_PT, LINE_H),
        ruler: bounds_at(left, ruler_y, right - left, RULER_PT),
        tone,
        mute,
    };
    #[cfg(target_os = "android")]
    let layout = android::stacked(layout, pt(dw), drawing);
    layout
}

#[must_use]
pub fn message_layout(dw: Pixels, height: Pixels, drawing: Drawing) -> MessageLayout {
    let (dw, d) = (f64::from(dw), f64::from(height));
    let body = d - MESSAGE_BOTTOM - BODY_TOP;
    let art = art_beside(dw, body, 0.5 * dw, drawing);
    let left = f64::from(art.visible.right()) + MESSAGE_GAP;
    MessageLayout {
        art,
        column: bounds_at(left, BODY_TOP, dw - MESSAGE_GAP - left, body),
    }
}

/// Who draws the window's close and minimize buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TitleButtons {
    /// The system, over the title strip.
    Overlaid,
    /// The system, on a title bar above the strip. A phone has none.
    Outside,
    /// Sone, on the title strip.
    Drawn,
}

impl TitleButtons {
    pub const SYSTEM: Self = if cfg!(target_os = "macos") {
        Self::Overlaid
    } else {
        Self::Outside
    };

    const fn name_x(self) -> f64 {
        match self {
            Self::Overlaid => 86.,
            Self::Outside => LIGHTS_X,
            Self::Drawn => LIGHTS_X + 2. * BUTTON + EQ_GAP,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrawnButtons {
    pub close: Bounds<Pixels>,
    pub minimize: Bounds<Pixels>,
}

#[must_use]
pub fn drawn_buttons() -> DrawnButtons {
    let button = |x| bounds_at(x, ROW_MID - BUTTON / 2., BUTTON, BUTTON);
    DrawnButtons {
        close: button(LIGHTS_X - BUTTON_PAD),
        minimize: button(LIGHTS_X - BUTTON_PAD + BUTTON),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TitleRow {
    pub header: Bounds<Pixels>,
    pub header_wide: Bounds<Pixels>,
    /// Settings on Mac, sound on the other platforms.
    pub corner: Bounds<Pixels>,
}

/// The privacy key stays available during discovery, when there's no tone key.
#[cfg(any(target_os = "ios", test))]
#[must_use]
pub fn ios_title_row(width: Pixels) -> (TitleRow, Bounds<Pixels>) {
    let right = f64::from(width);
    let key = |x| bounds_at(x, 0., IOS_KEY, IOS_KEY);
    let header = |end: f64| {
        bounds_at(
            LIGHTS_X,
            (IOS_KEY - HEADER_H) / 2.,
            end - LIGHTS_X - 6.,
            HEADER_H,
        )
    };
    let privacy = right - IOS_KEY;
    let sound = privacy - IOS_KEY;
    (
        TitleRow {
            header: header(sound),
            header_wide: header(privacy),
            corner: key(sound),
        },
        key(privacy),
    )
}

#[must_use]
pub fn title_row(width: Pixels, buttons: TitleButtons) -> TitleRow {
    let name_x = buttons.name_x();
    let glyph_right = f64::from(width) - LIGHTS_X + EQ_INK_INSET;
    let corner = if cfg!(target_os = "macos") {
        let center = glyph_right - EQ_GLYPH / 2.;
        let width = 42.;
        bounds_at(center - width / 2., 0., width, TITLE_PT)
    } else {
        bounds_at(glyph_right + EQ_PAD - EQ_W, ROW_MID - EQ_H / 2., EQ_W, EQ_H)
    };
    let top = ROW_MID - HEADER_H / 2.;
    let header = bounds_at(
        name_x,
        top,
        f64::from(corner.left()) - 6. - name_x,
        HEADER_H,
    );
    TitleRow {
        header,
        header_wide: if cfg!(target_os = "macos") {
            header
        } else {
            bounds_at(name_x, top, glyph_right - name_x, HEADER_H)
        },
        corner,
    }
}

fn bounds_at(x: f64, y: f64, w: f64, h: f64) -> Bounds<Pixels> {
    Bounds::new(point(pt(x), pt(y)), size(pt(w), pt(h)))
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a window measures far less than f32 holds exactly"
)]
const fn pt(v: f64) -> Pixels {
    gpui::px(v as f32)
}

const fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    lo.max(hi.min(v))
}

fn count(n: usize) -> f64 {
    u16::try_from(n).map_or_else(|_| f64::from(u16::MAX), f64::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::Fixture;
    use gpui::px;
    use proptest::prelude::*;
    use rstest::rstest;

    fn near(actual: Pixels, expected: f32) -> bool {
        (f32::from(actual) - expected).abs() < 0.01
    }

    fn window(w: f32, h: f32) -> Size<Pixels> {
        size(px(w), px(h))
    }

    const PLAYBAR: ArtBounds = ArtBounds::new(9.0, 49.4, 151.0, 106.6);
    const ONE_SL: ArtBounds = ArtBounds::new(42.6, 26.0, 117.4, 130.0);

    #[test]
    fn ios_title_leaves_two_independent_touch_targets() {
        for width in [320., 375., 390., 430.] {
            let (row, privacy) = ios_title_row(px(width));
            assert_eq!(privacy.size, size(px(44.), px(44.)));
            assert_eq!(row.corner.size, privacy.size);
            assert_eq!(privacy.right(), px(width));
            assert_eq!(row.corner.right(), privacy.left());
            assert_eq!(row.header.center().y, privacy.center().y);
            assert!(row.header.right() + px(6.) <= row.corner.left());
            assert!(row.header_wide.right() + px(6.) <= privacy.left());
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn mac_volume_slider_leaves_room_for_sound_and_mute() {
        for width in 300_u16..=380 {
            let m = metrics(window(f32::from(width), 420.));
            let level = level_layout(
                m.dw,
                m.display,
                Drawing {
                    art: Art::Playbar,
                    bounds: PLAYBAR,
                },
            );
            let knob = px(KNOB_WIDTH / 2.);
            let tone = level.tone.unwrap();
            assert_eq!(tone.size, window(44., 44.));
            assert!(level.ruler.left() - knob >= tone.right() + px(8.));
            assert!(level.ruler.right() + knob + px(8.) <= level.mute.left());
            assert_eq!(level.ruler.left(), m.dw - level.ruler.right());
            assert!(level.ruler.size.width >= px(150.));
        }
    }

    #[rstest]
    #[case::minimum(300., 420., 63., 57., 70., 221.)]
    #[case::default(320., 470., 68., 68., 85., 245.)]
    #[case::maximum(380., 600., 83., 68., 96., 364.)]
    #[case::narrow_tall(300., 600., 63., 68., 96., 364.)]
    #[case::wide_short(380., 420., 83., 60., 82., 206.)]
    #[case::between(340., 540., 73., 68., 96., 304.)]
    fn main_screen_matches_the_design_table(
        #[case] w: f32,
        #[case] h: f32,
        #[case] col: f32,
        #[case] key: f32,
        #[case] tray: f32,
        #[case] display: f32,
    ) {
        let m = metrics(window(w, h));
        assert_eq!(
            (m.col, m.key, m.tray, m.display),
            (px(col), px(key), px(tray), px(display))
        );
    }

    const PLAYBAR_AND_SUB: PageShape = PageShape::HOME_THEATRE.union(PageShape::SUB);

    #[rstest]
    #[case::kitchen_min(fixture_shape(Fixture::SoundKitchen), (300., 420.), (14., 53., 115., 221., 57.))]
    #[case::kitchen_default(fixture_shape(Fixture::SoundKitchen), (320., 470.), (14., 60., 122., 245., 68.))]
    #[case::living_room_min(fixture_shape(Fixture::Sound), (300., 420.), (14., 53., 169., 221., 57.))]
    #[case::living_room_default(fixture_shape(Fixture::Sound), (320., 470.), (14., 60., 176., 245., 68.))]
    #[case::bedroom_min(fixture_shape(Fixture::SoundBedroom), (300., 420.), (6., 44., 204., 222., 56.))]
    #[case::bedroom_default(fixture_shape(Fixture::SoundBedroom), (320., 470.), (10., 44., 212., 245., 68.))]
    #[case::bedroom_max(fixture_shape(Fixture::SoundBedroom), (380., 600.), (14., 60., 236., 364., 68.))]
    #[case::playbar_and_sub_min(PLAYBAR_AND_SUB, (300., 420.), (8.5, 44., 203., 221., 57.))]
    #[case::playbar_and_sub_default(PLAYBAR_AND_SUB, (320., 470.), (10., 44., 206., 245., 68.))]
    fn page_matches_the_design_table(
        #[case] shape: PageShape,
        #[case] (w, h): (f32, f32),
        #[case] (gap, latch, need, display, key): (f32, f32, f32, f32, f32),
    ) {
        let page = page_layout(&metrics(window(w, h)), shape);
        assert_eq!(
            (
                page.gap,
                page.latch_key,
                page.need,
                page.metrics.display,
                page.metrics.key
            ),
            (px(gap), px(latch), px(need), px(display), px(key))
        );
    }

    fn fixture_shape(fixture: Fixture) -> PageShape {
        let vm = fixture.vm();
        let current = vm.current.expect("a page fixture has a current room");
        PageShape::of(&current, vm.page).expect("a page fixture shows a page")
    }

    #[rstest]
    #[case::first(0, 12.)]
    #[case::second(1, 88.)]
    #[case::last(3, 240.)]
    fn column_starts_at_the_margin_plus_whole_columns(#[case] i: usize, #[case] x: f32) {
        assert_eq!(metrics(window(320., 540.)).col_x(i), px(x));
    }

    #[rstest]
    #[case::none(0, 0.)]
    #[case::one(1, 68.)]
    #[case::two(2, 144.)]
    #[case::four(4, 296.)]
    fn span_covers_columns_and_their_gutters(#[case] n: usize, #[case] w: f32) {
        assert_eq!(metrics(window(320., 540.)).span(n), px(w));
    }

    #[rstest]
    #[case::one(1, 96.)]
    #[case::two(2, 121.)]
    #[case::three(3, 121.)]
    #[case::four(4, 121.)]
    #[case::five(5, 217.)]
    #[case::six(6, 217.)]
    fn rooms_need_the_same_height_however_they_are_grouped(
        #[case] rooms: usize,
        #[case] expected: f64,
    ) {
        assert!((room_section(68., rooms) - expected).abs() < 0.01);
    }

    #[rstest]
    fn full_display_at_the_default_size_matches_the_design() {
        let m = metrics(window(320., 470.));
        let full = level_layout(
            m.dw,
            m.display,
            Drawing {
                art: Art::Playbar,
                bounds: PLAYBAR,
            },
        );
        let LevelLayout {
            body,
            numeral,
            ruler,
            mute,
            ..
        } = full;
        assert_eq!(body.height, px(173.));
        assert_eq!(numeral.size, px(77.));
        assert_eq!(numeral.width, px(94.));
        assert_eq!(full.art.square.round(), px(162.));
        assert_eq!(full.art.visible.size.width.round(), px(144.));
        assert_eq!(full.art.visible.size.height.round(), px(58.));
        assert_eq!(full.art.visible.origin.x, px(22.));
        assert_eq!(numeral.right, m.dw - px(22.));
        assert_eq!(mute.center().x, m.dw - px(23.));
        assert!(mute.top() < ruler.top() && mute.bottom() > ruler.top() + px(4.));
        assert_eq!(ruler.origin.y, m.display - px(26.));
    }

    #[rstest]
    fn picture_at_the_minimum_size_clears_the_widest_caption() {
        let m = metrics(window(300., 420.));
        let full = level_layout(
            m.dw,
            m.display,
            Drawing {
                art: Art::Playbar,
                bounds: PLAYBAR,
            },
        );
        assert_eq!(full.numeral.width, px(88.));
        assert!(near(full.art.visible.right(), 148.));
        assert!(near(full.art.square, 141.97));
    }

    #[rstest]
    fn message_column_starts_16_right_of_the_picture() {
        let m = metrics(window(320., 540.));
        let full = message_layout(
            m.dw,
            m.display,
            Drawing {
                art: Art::Generic,
                bounds: ArtBounds::new(48.8, 28.0, 111.2, 128.0),
            },
        );
        let column = full.column;
        assert_eq!(column.origin.x, full.art.visible.right() + px(16.));
        assert_eq!(column.right(), m.dw - px(16.));
    }

    #[rstest]
    fn grouped_member_sits_behind_and_right_of_the_leader() {
        let leader = place(PLAYBAR, px(180.), point(px(14.), px(70.)));
        let member = behind(&leader, ONE_SL);
        let w = leader.visible.size.width;
        let h = leader.visible.size.height;
        assert!(near(member.square, 93.6));
        assert!(near(
            member.visible.origin.x,
            f32::from(leader.visible.origin.x + w * 0.58)
        ));
        assert!(near(
            member.visible.bottom(),
            f32::from(leader.visible.bottom() - px(14.).min(h * 0.35))
        ));
    }

    #[rstest]
    fn fit_centres_the_visible_drawing_and_honours_the_cap() {
        let area = bounds_at(9., 9., 74., 40.);
        let fitted = fit(ONE_SL, area, Some(px(30.)));
        assert_eq!(fitted.square, px(30.));
        assert!(near(fitted.visible.center().x, f32::from(area.center().x)));
        assert!(near(fitted.visible.center().y, f32::from(area.center().y)));
        let uncapped = fit(ONE_SL, area, None);
        assert!(near(uncapped.visible.size.height, 40.));
    }

    proptest! {
        #[test]
        fn main_screen_fills_the_window(w in 300u16..=380, h in 420u16..=600) {
            let (w, h) = (f32::from(w), f32::from(h));
            let m = metrics(window(w, h));
            let rows = TITLE_STRIP + m.display + DISPLAY_GAP + m.tray + TRAY_GAP + m.key + MARGIN;
            prop_assert_eq!(rows, px(h));
            prop_assert_eq!(m.transport_y() + m.key + MARGIN, px(h));
            prop_assert!(
                m.display >= DISPLAY_MIN || m.tray == px(64.),
                "{w}x{h}: D {} below DMIN with a {} tray", m.display, m.tray
            );
            prop_assert!(
                m.display <= m.display_max() + px(1.) || m.key == px(68.),
                "{w}x{h}: D {} above DMAX {} with {} keys", m.display, m.display_max(), m.key
            );
        }

        #[test]
        fn picture_stays_clear_of_the_readout(
            w in 300u16..=380,
            h in 420u16..=600,
            (x0, x1) in (0f32..150.).prop_flat_map(|x0| (Just(x0), x0 + 10. ..=160.)),
            (y0, y1) in (0f32..150.).prop_flat_map(|y0| (Just(y0), y0 + 10. ..=160.)),
        ) {
            let m = metrics(window(f32::from(w), f32::from(h)));
            let drawing = Drawing { art: Art::Generic, bounds: ArtBounds::new(x0, y0, x1, y1) };
            let full = level_layout(m.dw, m.display, drawing);
            let numeral = full.numeral;
            let column = numeral.right - numeral.width.max(CAPTION_BOX);
            prop_assert!(
                full.art.visible.right() + px(14.) <= column + px(0.01),
                "{w}x{h}: picture ends at {} but the readout starts at {column}",
                full.art.visible.right()
            );
        }

        #[test]
        fn title_row_clears_the_buttons_and_the_corner_key(
            w in 300u16..=380,
            (buttons, clear_of) in prop::sample::select(vec![
                (TitleButtons::Overlaid, px(76.)),
                (TitleButtons::Outside, px(14.)),
                (TitleButtons::Drawn, drawn_buttons().minimize.right() + px(6.)),
            ]),
        ) {
            let width = px(f32::from(w));
            let row = title_row(width, buttons);
            prop_assert!(row.header.left() >= clear_of, "the name runs into the {buttons:?} buttons");
            let corner = row.corner;
            prop_assert!(row.header.right() + px(6.) <= corner.left());
            prop_assert!(corner.right() <= width);
            prop_assert!(row.header.size.width >= px(140.), "{w}: header {}", row.header.size.width);
            let ink_right = corner.left() + (corner.size.width + EQUALIZER_GLYPH) / 2.
                - EQUALIZER_GLYPH / 24.;
            prop_assert!((ink_right - (width - px(14.))).abs() < px(0.01));
            if cfg!(target_os = "macos") {
                prop_assert_eq!(row.header_wide, row.header);
            } else {
                prop_assert_eq!(row.header_wide.right(), corner.center().x + EQUALIZER_GLYPH / 2.);
            }
            prop_assert!(corner.top() >= px(0.) && corner.bottom() <= TITLE_STRIP);
        }

        #[test]
        fn every_sound_page_fits(
            w in 300u16..=380,
            h in 420u16..=600,
            main in prop_oneof![
                Just(PageShape::empty()),
                Just(PageShape::BALANCE),
                Just(PageShape::HOME_THEATRE),
            ],
            sub in prop_oneof![Just(PageShape::empty()), Just(PageShape::SUB)],
        ) {
            let m = metrics(window(f32::from(w), f32::from(h)));
            let shape = main | sub;
            let layout = page_layout(&m, shape);
            let p = layout.metrics;
            let (above, below) = (
                layout.page_y - TITLE_STRIP,
                TITLE_STRIP + p.display - layout.page_y - layout.need,
            );
            prop_assert!(
                (above - px(4.)).abs() < px(0.01) && below >= px(14.),
                "{w}x{h} {shape:?}: {above} above and {below} below the page is not at the top"
            );
            prop_assert!(
                layout.page_y + layout.need <= TITLE_STRIP + p.display,
                "{w}x{h} {shape:?}: page ends at {} past the body's {}",
                layout.page_y + layout.need, TITLE_STRIP + p.display
            );
            prop_assert!(p.display >= m.display && p.key >= px(48.) && p.tray >= px(64.));
            prop_assert_eq!(p.transport_y() + p.key + MARGIN, px(f32::from(h)));
        }
    }
}
