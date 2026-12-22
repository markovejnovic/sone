//! Where everything sits: the layout algorithm of design.md section 2, in points.
//!
//! Started as a port of `docs/design/final/src/dial.js` (`metrics`, the `need*` functions,
//! `display`, `fitted`). Screens call [`metrics`] with `window.viewport_size()` in every render;
//! it is a handful of arithmetic. Everything is absolutely positioned from these numbers, in
//! window coordinates unless a doc says otherwise.
//!
//! Laws, checked by the property tests below for every window from 300 x 420 to 380 x 600:
//!
//! - the main screen's rows sum to the window height exactly;
//! - the main display is at least [`DISPLAY_MIN`] unless the tray is down to 64, and at most
//!   one point over [`Metrics::display_max`] (the keys take the growth with a `floor`) unless
//!   the keys are up to 68; past that cap the display takes the rest, as in dial.js;
//! - every Sound page a room can have fits the display's body, which grows only by what the
//!   keys and the tray give way, and the rows still sum to the window height;
//! - the full display's picture, whatever its drawing, ends 14 left of the numeral box and of
//!   [`CAPTION_BOX`];
//! - the title row's header starts right of the traffic lights and ends clear of the equalizer.
//!
//! The internals compute in `f64`, as JavaScript does, and convert at the edges: in `f32`,
//! `1.06 * 75` rounds to 79 where dial.js gets 80 (the tray at 348 pt wide).
//!
//! Departures from dial.js:
//!
//! - the display runs the window's full width and up behind the title strip, whose row holds
//!   the room's name, its flags and the equalizer button; the body under it is `D` tall;
//! - there is no function row, and the Sound page replaces the display's body rather than the
//!   operating rows, so the display has one layout;
//! - the full display's art square clears [`CAPTION_BOX`] as well as `numBox`. dial.js clears
//!   only `numBox`, and below `N` 75 the caption is the wider of the two, so `GROUP VOLUME`
//!   would run over a Playbar or a Five pair.
#![allow(
    clippy::suboptimal_flops,
    reason = "formula for formula with dial.js; fused rounding would drift from the reference"
)]

use gpui::{Bounds, Pixels, Point, Size, point, size};

use crate::vm::{Art, Current, Page};

const P: f64 = 12.;
const G: f64 = 8.;
const T: f64 = 38.;
const GD: f64 = 10.;
const GT: f64 = 12.;
const DMIN: f64 = 172.;
const FAD: f64 = 40.;
const BR: f64 = 22.;
const BALANCE_PAD_H: f64 = 6.;
/// `GROUP VOLUME`, the widest caption, sets 88.5 wide in 9 pt Bold tracked 0.12 em
/// (CoreText, macOS 27); dial-screens insets it 3 from the numeral's right. Rounded up.
const CAPTION_W: f64 = 92.;
/// The art's viewBox side (`dial_art::VIEWBOX`).
const VIEWBOX: f64 = 160.;

/// `P`: the outer margin, left, right and bottom.
pub const MARGIN: Pixels = pt(P);
/// `G`: the gutter between columns and between key rows.
pub const GUTTER: Pixels = pt(G);
/// `T`: the title strip, the window's drag area, over the display's title row.
pub const TITLE_STRIP: Pixels = pt(T);
/// `gD`: display to room tray.
pub const DISPLAY_GAP: Pixels = pt(GD);
/// `gT`: room tray to transport row; holds the printed group bracket.
pub const TRAY_GAP: Pixels = pt(GT);
/// `DMIN`: the smallest main-screen display.
pub const DISPLAY_MIN: Pixels = pt(DMIN);
/// A fader, and a channel row.
pub const FADER: Pixels = pt(FAD);
/// The gap above a key row that carries a printed bracket (`HOME THEATRE`).
pub const BRACKET_ROW_GAP: Pixels = pt(BR);
/// Extra room under the balance fader for its `L` `R` end letters.
pub const BALANCE_PAD: Pixels = pt(BALANCE_PAD_H);
/// The widest numeral caption and its inset, measured from the numeral's right edge; the full
/// display's picture clears it as it clears the numeral box.
pub const CAPTION_BOX: Pixels = pt(CAPTION_W);
/// The display's content inset from the keypad's edges: the now-playing line's and the ruler's,
/// the mute button's on the right, and the gap between the picture and the readout.
const INSET: f64 = 14.;
/// The picture's and the numeral's inset from the keypad's edges: 8 deeper than the controls
/// under them, so the readout sits in from the line, the ruler and the mute button.
const READOUT_INSET: f64 = INSET + 8.;
/// Half the ruler's knob (`dial_ui::ruler`), which overhangs the track's ends at 0 and 100.
const KNOB_HALF: f64 = 9.;
/// The equalizer button's glyph, centred in the button.
pub const EQUALIZER_GLYPH: Pixels = pt(EQ_GLYPH);
const EQ_GLYPH: f64 = 18.;
/// The equalizer button's width and height.
const EQ_W: f64 = 30.;
const EQ_H: f64 = 24.;
/// The glyph's inset in its button, so the glyph, not the button, lines up with the text.
const EQ_PAD: f64 = (EQ_W - EQ_GLYPH) / 2.;
/// The header's gap before the equalizer's glyph: 6 clear of the button.
const EQ_GAP: f64 = 12.;
/// The title row's centre line, the traffic lights' at `(14, 14)`, and where the room's name
/// starts: right of them on macOS, at the edge's inset where there are none (iOS).
const ROW_MID: f64 = 20.;
const NAME_X: f64 = if cfg!(target_os = "macos") {
    86.
} else {
    LIGHTS_X
};
/// The close button's left edge (`traffic_light_position`), which the equalizer's ink mirrors at
/// the right; the equalizer glyph's ink stops 1 of its 24 units inside its box.
const LIGHTS_X: f64 = 14.;
const EQ_INK_INSET: f64 = EQ_GLYPH / 24.;
const HEADER_H: f64 = 18.;

/// The main screen's sizes for one window size (design.md section 2.2).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    pub window: Size<Pixels>,
    /// `C`: one of the four key columns.
    pub col: Pixels,
    /// `Dw`: the display's and the keypad's width.
    pub dw: Pixels,
    /// The transport row.
    pub key: Pixels,
    /// The room-key row.
    pub tray: Pixels,
    /// `D`: the display's body, under the title strip.
    pub display: Pixels,
}

/// The main screen's sizes for a window whose content is `window`.
#[must_use]
pub fn metrics(window: Size<Pixels>) -> Metrics {
    let (w, h) = (f64::from(window.width), f64::from(window.height));
    let col = (w - 2. * P - 3. * G) / 4.;
    let dw = w - 2. * P;
    let key = clamp((0.84 * col).round(), 48., 60.);
    let tray = clamp((1.06 * col).round(), 64., 82.);
    let (key, tray) = give_way(key, tray, DMIN - (h - chrome(key, tray)));
    let (key, tray) = grow(key, tray, h - chrome(key, tray) - display_max(dw));
    Metrics {
        window,
        col: pt(col),
        dw: pt(dw),
        key: pt(key),
        tray: pt(tray),
        display: pt(h - chrome(key, tray)),
    }
}

/// `DMAX`: the display height at which the keys grow instead.
fn display_max(dw: f64) -> f64 {
    (0.8 * dw).round()
}

/// The main screen's height minus its display.
fn chrome(key: f64, tray: f64) -> f64 {
    T + GD + tray + GT + key + P
}

/// A short window: the keys (half of it), then the tray, shrink to give the display `need` more
/// points.
fn give_way(key: f64, tray: f64, need: f64) -> (f64, f64) {
    if need <= 0. {
        return (key, tray);
    }
    let shrunk = (key - (need / 2.).ceil()).max(48.);
    let need = need - (key - shrunk);
    (shrunk, (tray - need.max(0.)).max(64.))
}

/// A page the display's body cannot hold: the keys, down to 48, then the tray, down to 64,
/// shrink to give it `need` more points.
fn make_room(key: f64, tray: f64, need: f64) -> (f64, f64) {
    if need <= 0. {
        return (key, tray);
    }
    let shrunk = (key - need.ceil()).max(48.);
    let need = need - (key - shrunk);
    (shrunk, (tray - need.max(0.)).max(64.))
}

/// A tall window: the tray, then the keys, grow to take `extra` points from the display.
fn grow(key: f64, tray: f64, extra: f64) -> (f64, f64) {
    if extra <= 0. {
        return (key, tray);
    }
    let grown = (tray + (0.4 * extra).round()).min(96.);
    let extra = extra - (grown - tray);
    ((key + extra.floor()).min(68.), grown)
}

impl Metrics {
    /// `DMAX`: the display height at which the keys grow instead of the display.
    #[must_use]
    pub fn display_max(&self) -> Pixels {
        pt(display_max(f64::from(self.dw)))
    }

    /// The left edge of key column `i` (0..4).
    #[must_use]
    pub fn col_x(&self, i: usize) -> Pixels {
        pt(P + count(i) * (f64::from(self.col) + G))
    }

    /// The width of `n` adjacent columns and the gutters between them.
    #[must_use]
    pub fn span(&self, n: usize) -> Pixels {
        pt(count(n) * f64::from(self.col) + count(n.saturating_sub(1)) * G)
    }

    /// The main screen's tray top.
    #[must_use]
    pub fn tray_y(&self) -> Pixels {
        TITLE_STRIP + self.display + DISPLAY_GAP
    }

    /// The transport row top, the last row: it ends at the bottom margin.
    #[must_use]
    pub fn transport_y(&self) -> Pixels {
        self.tray_y() + self.tray + TRAY_GAP
    }

    /// The width of each of `rooms` room keys: equal keys across the display width, at least
    /// 64 wide past four rooms (the tray then scrolls).
    #[must_use]
    pub fn room_key_width(&self, rooms: usize) -> Pixels {
        let n = rooms.max(1);
        let w = (f64::from(self.dw) - count(n - 1) * G) / count(n);
        pt(if n > 4 { w.max(64.) } else { w })
    }
}

/// What decides the Sound page's height (design.md section 2.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PageShape {
    pub home_theatre: bool,
    pub balance: bool,
    pub sub: bool,
}

impl PageShape {
    /// The shape of `page` for the current room; `None` for the keypad.
    #[must_use]
    pub const fn of(current: &Current, page: Page) -> Option<Self> {
        match page {
            Page::Keypad => None,
            Page::Sound => Some(Self {
                home_theatre: current.sound.home_theatre.is_some(),
                balance: current.sound.balance.is_some(),
                sub: current.sound.sub.is_some(),
            }),
        }
    }
}

/// The gap between page rows, a latch key in the compact form, and the narrowest gap.
const ROW_GAP: f64 = 14.;
const ROW_GAP_COMPACT: f64 = 10.;
const LATCH_COMPACT: f64 = 44.;
const GAP_MIN: f64 = 6.;
/// The least room above and below a page in the display's body; it is centred in the rest.
const PAGE_TOP: f64 = 4.;
const PAGE_BOTTOM: f64 = 14.;

/// The height a page of `shape` asks for, with `gap` between rows and `latch` tall latch keys.
fn need_pt(shape: PageShape, gap: f64, latch: f64) -> f64 {
    let latch = FAD + if shape.home_theatre { BR } else { gap } + latch;
    let surround = if shape.home_theatre { gap + FAD } else { 0. };
    let balance = if shape.balance {
        gap + BALANCE_PAD_H + FAD
    } else {
        0.
    };
    let sub = if shape.sub { gap + FAD } else { 0. };
    latch + surround + balance + sub
}

/// How many row gaps [`need_pt`] counts for `shape`.
fn gap_count(shape: PageShape) -> f64 {
    [
        !shape.home_theatre,
        shape.home_theatre,
        shape.balance,
        shape.sub,
    ]
    .into_iter()
    .filter(|has| *has)
    .map(|_| 1.)
    .sum()
}

/// A page screen: the page in the display's body, and the sizes the screen is drawn at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageLayout {
    /// The main screen's sizes, but for keys and a tray that gave way to a page the display's
    /// body could not otherwise hold.
    pub metrics: Metrics,
    /// The gap between page rows.
    pub gap: Pixels,
    /// A latch key's height.
    pub latch_key: Pixels,
    /// The height the page asks for.
    pub need: Pixels,
    /// The page's top, in window coordinates: centred in the display's body, at least 4 under
    /// the title strip and 14 over the body's bottom.
    pub page_y: Pixels,
    /// The page's height, what it asks for.
    pub page_h: Pixels,
}

/// Lays out a page of `shape` in the display's body (design.md section 2.3).
///
/// It takes the first that fits the body: regular rows; compact ones; compact ones with the
/// gaps narrowed down to 6; and last the keys, then the tray, giving way.
#[must_use]
pub fn page_layout(m: &Metrics, shape: PageShape) -> PageLayout {
    let room = f64::from(m.display) - PAGE_TOP - PAGE_BOTTOM;
    let regular_latch = clamp(f64::from(m.key) - 4., 46., 60.);
    let (gap, latch) = if need_pt(shape, ROW_GAP, regular_latch) <= room {
        (ROW_GAP, regular_latch)
    } else {
        let short = need_pt(shape, ROW_GAP_COMPACT, LATCH_COMPACT) - room;
        let gaps = gap_count(shape);
        let gap = if short > 0. && gaps > 0. {
            (ROW_GAP_COMPACT - short / gaps).max(GAP_MIN)
        } else {
            ROW_GAP_COMPACT
        };
        (gap, LATCH_COMPACT)
    };
    let need = need_pt(shape, gap, latch);
    let (key, tray) = make_room(f64::from(m.key), f64::from(m.tray), need - room);
    let display = f64::from(m.window.height) - chrome(key, tray);
    PageLayout {
        metrics: Metrics {
            key: pt(key),
            tray: pt(tray),
            display: pt(display),
            ..*m
        },
        gap: pt(gap),
        latch_key: pt(latch),
        need: pt(need),
        page_y: pt(T + clamp(
            (display - need) / 2.,
            PAGE_TOP,
            display - need - PAGE_BOTTOM,
        )),
        page_h: pt(need),
    }
}

/// The visible drawing of a speaker picture in its 160-unit viewBox (`dial_art::ArtFile::bounds`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArtBounds {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl From<[f32; 4]> for ArtBounds {
    fn from([x0, y0, x1, y1]: [f32; 4]) -> Self {
        Self { x0, y0, x1, y1 }
    }
}

impl ArtBounds {
    /// Visible width per point of square; at least one viewBox unit, so nothing divides by 0.
    fn width_ratio(self) -> f64 {
        f64::from(self.x1 - self.x0).max(1.) / VIEWBOX
    }

    fn height_ratio(self) -> f64 {
        f64::from(self.y1 - self.y0).max(1.) / VIEWBOX
    }
}

/// A picture to lay out: which drawing, and where its visible part sits in the viewBox.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drawing {
    pub art: Art,
    pub bounds: ArtBounds,
}

/// Where a picture goes: the square its 160-unit canvas is drawn at, and its visible part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    /// `S`: the side the whole viewBox is drawn at.
    pub square: Pixels,
    /// The square's top-left.
    pub origin: Point<Pixels>,
    /// The visible drawing, in the same coordinates as `origin`.
    pub visible: Bounds<Pixels>,
}

/// Draws the canvas at `square` so the visible drawing's top-left lands on `visible_at`.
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
            bounds.width_ratio() * square,
            bounds.height_ratio() * square,
        ),
    }
}

/// The largest picture whose visible drawing fits `area`, centred in it; `cap` limits the square.
#[must_use]
pub fn fit(bounds: ArtBounds, area: Bounds<Pixels>, cap: Option<Pixels>) -> Placement {
    let (w, h) = (f64::from(area.size.width), f64::from(area.size.height));
    let square = (w / bounds.width_ratio())
        .min(h / bounds.height_ratio())
        .min(cap.map_or(f64::INFINITY, f64::from));
    place_pt(
        bounds,
        square,
        (
            f64::from(area.origin.x) + (w - bounds.width_ratio() * square) / 2.,
            f64::from(area.origin.y) + (h - bounds.height_ratio() * square) / 2.,
        ),
    )
}

/// The first other member's picture behind a grouped leader (design.md section 5.2): at
/// `0.52 S`, its visible left at the leader's visible `x + 0.58 w`, its visible bottom
/// `min(14, 0.35 h)` above the leader's.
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
            f64::from(visible.bottom()) - member.height_ratio() * square - lift,
        ),
    )
}

/// What the display's body shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Content {
    /// The numeral, the now-playing line and the ruler.
    Level,
    /// The discovering and no-speakers message; no numeral, no footer.
    Message,
}

/// The volume numeral's box (right-aligned).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Numeral {
    /// `N`: font size and line height.
    pub size: Pixels,
    /// The font size for `100`, which fits the same box.
    pub hundred: Pixels,
    /// Room for two tabular digits.
    pub width: Pixels,
    /// The x of the numeral's right edge, in body coordinates.
    pub right: Pixels,
    pub top: Pixels,
    /// The caption's top (`VOLUME`, `MUTED`, ...).
    pub caption_top: Pixels,
}

/// The display's readout, by [`Content`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Readout {
    Level {
        numeral: Numeral,
        /// The now-playing line, 17 tall.
        line: Bounds<Pixels>,
        /// The ruler: a 4 high track at its top, ticks under it; its knob overhangs both ends
        /// by half its width.
        ruler: Bounds<Pixels>,
        /// The mute button, right of the ruler, its glyph centred on the track and ending where
        /// the numeral does.
        mute: Bounds<Pixels>,
    },
    /// The message column, lines centred vertically in it.
    Message(Bounds<Pixels>),
}

/// The display's body (design.md section 2.4), in body coordinates: `(0, 0)` is the keypad's
/// left edge under the title strip, and `dw` is the width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DisplayLayout {
    pub body_top: Pixels,
    /// `Bh`.
    pub body_height: Pixels,
    pub art: Placement,
    /// The first other member's picture, drawn first (grouped only).
    pub behind: Option<Placement>,
    pub readout: Readout,
}

/// Lays out a display body `height` tall and `dw` wide.
#[must_use]
pub fn display_layout(
    dw: Pixels,
    height: Pixels,
    drawing: Drawing,
    behind_member: Option<ArtBounds>,
    content: Content,
) -> DisplayLayout {
    const BODY_TOP: f64 = 10.;
    let (dw, d) = (f64::from(dw), f64::from(height));
    // The now-playing line, the gap the knob reaches into, and the ruler.
    let footer_top = d - 12. - (17. + 13. + 14.);
    let body_bottom = match content {
        Content::Level => footer_top - 6.,
        Content::Message => d - 18.,
    };
    let bh = body_bottom - BODY_TOP;
    let n = clamp((0.56 * bh).min(0.26 * dw), 44., 96.).round();
    let num_box = (1.22 * n).round();
    let beside = match content {
        Content::Level => num_box.max(CAPTION_W),
        Content::Message => 0.5 * dw,
    };
    let bounds = drawing.bounds;
    let square = clamp(
        224f64
            .min((dw - 2. * READOUT_INSET - beside - INSET) / bounds.width_ratio())
            .min((bh - 2.) / bounds.height_ratio()),
        64.,
        224.,
    );
    let low = if drawing.art.sits_low() { 2. } else { 0. };
    let art = place_pt(
        bounds,
        square,
        (
            READOUT_INSET,
            BODY_TOP + (bh - bounds.height_ratio() * square) / 2. + low,
        ),
    );
    let ruler_y = footer_top + 17. + 13.;
    let readout = match content {
        Content::Level => {
            let top = BODY_TOP + (bh - 0.86 * n - INSET) / 2.;
            Readout::Level {
                numeral: Numeral {
                    size: pt(n),
                    hundred: pt((0.8 * n).round()),
                    width: pt(num_box),
                    right: pt(dw - READOUT_INSET),
                    top: pt(top),
                    caption_top: pt(top + n + 2.),
                },
                line: bounds_at(INSET, footer_top, dw - 2. * INSET, 17.),
                ruler: bounds_at(
                    INSET + KNOB_HALF,
                    ruler_y,
                    dw - 2. * INSET - 2. * KNOB_HALF - EQ_GLYPH - EQ_GAP,
                    14.,
                ),
                mute: bounds_at(
                    dw - INSET + EQ_PAD - EQ_W,
                    ruler_y + 2. - EQ_H / 2.,
                    EQ_W,
                    EQ_H,
                ),
            }
        }
        Content::Message => {
            let left = READOUT_INSET + bounds.width_ratio() * square + 16.;
            Readout::Message(bounds_at(left, BODY_TOP, dw - 16. - left, bh))
        }
    };
    DisplayLayout {
        body_top: pt(BODY_TOP),
        body_height: pt(bh),
        behind: behind_member.map(|member| behind(&art, member)),
        art,
        readout,
    }
}

/// The display's title row, in window coordinates, beside the traffic lights.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TitleRow {
    /// The room's name and its flags, left of the equalizer.
    pub header: Bounds<Pixels>,
    /// A header with no equalizer (discovery's), out to where the equalizer's ink ends.
    pub header_wide: Bounds<Pixels>,
    /// The equalizer button; its glyph's ink ends as far from the right edge as the traffic
    /// lights start from the left.
    pub equalizer: Bounds<Pixels>,
}

/// Lays out the title row of a window `width` wide.
#[must_use]
pub fn title_row(width: Pixels) -> TitleRow {
    // The glyph's ink, not its hover pill, mirrors the traffic lights' inset.
    let glyph_right = f64::from(width) - LIGHTS_X + EQ_INK_INSET;
    let top = ROW_MID - HEADER_H / 2.;
    TitleRow {
        header: bounds_at(
            NAME_X,
            top,
            glyph_right - EQ_GLYPH - EQ_GAP - NAME_X,
            HEADER_H,
        ),
        header_wide: bounds_at(NAME_X, top, glyph_right - NAME_X, HEADER_H),
        equalizer: bounds_at(glyph_right + EQ_PAD - EQ_W, ROW_MID - EQ_H / 2., EQ_W, EQ_H),
    }
}

fn bounds_at(x: f64, y: f64, w: f64, h: f64) -> Bounds<Pixels> {
    Bounds::new(point(pt(x), pt(y)), size(pt(w), pt(h)))
}

/// Points as GPUI stores them.
#[allow(
    clippy::cast_possible_truncation,
    reason = "Pixels is f32; layout values are a few hundred points, far inside its exact range"
)]
const fn pt(v: f64) -> Pixels {
    gpui::px(v as f32)
}

/// `Math.max(lo, Math.min(hi, v))`, as dial.js clamps: `lo` wins when `hi < lo`, and it never
/// panics (unlike `f64::clamp`).
const fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    lo.max(hi.min(v))
}

/// A count as points; counts past `u16::MAX` saturate, far beyond any row or room count.
fn count(n: usize) -> f64 {
    u16::try_from(n).map_or_else(|_| f64::from(u16::MAX), f64::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::fixture;
    use gpui::px;
    use proptest::prelude::*;
    use rstest::rstest;

    /// Whether `actual` is `expected` to within a hundredth of a point (f64 maths, f32 storage).
    fn near(actual: Pixels, expected: f32) -> bool {
        (f32::from(actual) - expected).abs() < 0.01
    }

    fn window(w: f32, h: f32) -> Size<Pixels> {
        size(px(w), px(h))
    }

    const PLAYBAR: [f32; 4] = [9.0, 49.4, 151.0, 106.6];
    const ONE_SL: [f32; 4] = [42.6, 26.0, 117.4, 130.0];

    /// design.md section 2.2's table.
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

    /// A Playbar with a Sub: a home theatre's tallest Sound page. No fixture has one.
    const PLAYBAR_AND_SUB: PageShape = PageShape {
        home_theatre: true,
        balance: false,
        sub: true,
    };

    /// design.md section 2.3's table: every Sound page fixture, and the tallest page, at the
    /// three named sizes: row gap, latch key, need, the display's body and the keys.
    #[rstest]
    #[case::kitchen_min(fixture_shape("soundKitchen"), (300., 420.), (14., 53., 107., 221., 57.))]
    #[case::kitchen_default(fixture_shape("soundKitchen"), (320., 470.), (14., 60., 114., 245., 68.))]
    #[case::living_room_min(fixture_shape("sound"), (300., 420.), (14., 53., 169., 221., 57.))]
    #[case::living_room_default(fixture_shape("sound"), (320., 470.), (14., 60., 176., 245., 68.))]
    #[case::bedroom_min(fixture_shape("soundBedroom"), (300., 420.), (10., 44., 200., 221., 57.))]
    #[case::bedroom_default(fixture_shape("soundBedroom"), (320., 470.), (10., 44., 200., 245., 68.))]
    #[case::bedroom_max(fixture_shape("soundBedroom"), (380., 600.), (14., 60., 228., 364., 68.))]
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

    fn fixture_shape(name: &str) -> PageShape {
        let vm = fixture(name).expect("the fixture exists");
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
    #[case::two_rooms(320., 2, 144.)]
    #[case::four_rooms_are_columns(320., 4, 68.)]
    #[case::four_rooms_at_minimum_stay_equal(300., 4, 63.)]
    #[case::six_rooms_keep_64(300., 6, 64.)]
    fn room_keys_share_the_width(#[case] width: f32, #[case] rooms: usize, #[case] w: f32) {
        assert_eq!(metrics(window(width, 540.)).room_key_width(rooms), px(w));
    }

    /// design.md section 2.4: "At the default size: Bh 173, N 77, Playbar square 162 (visible 144 x 58)".
    #[test]
    fn full_display_at_the_default_size_matches_the_design() {
        let m = metrics(window(320., 470.));
        let full = display_layout(
            m.dw,
            m.display,
            Drawing {
                art: Art::Playbar,
                bounds: PLAYBAR.into(),
            },
            None,
            Content::Level,
        );
        let Readout::Level {
            numeral,
            ruler,
            mute,
            ..
        } = full.readout
        else {
            unreachable!("a Level display has a level readout");
        };
        assert_eq!(full.body_height, px(173.));
        assert_eq!(numeral.size, px(77.));
        assert_eq!(numeral.width, px(94.));
        assert_eq!(full.art.square.round(), px(162.));
        assert_eq!(full.art.visible.size.width.round(), px(144.));
        assert_eq!(full.art.visible.size.height.round(), px(58.));
        assert_eq!(full.art.visible.origin.x, px(22.));
        assert_eq!(numeral.right, m.dw - px(22.));
        assert_eq!(mute.right() - px(6.), m.dw - px(14.));
        assert!(mute.top() < ruler.top() && mute.bottom() > ruler.top() + px(4.));
        assert_eq!(ruler.origin.y, m.display - px(26.));
    }

    /// At the minimum size the numeral box (88) is narrower than `GROUP VOLUME`; the Playbar
    /// still ends 14 left of the caption instead of running under its `G`.
    #[test]
    fn picture_at_the_minimum_size_clears_the_widest_caption() {
        let m = metrics(window(300., 420.));
        let full = display_layout(
            m.dw,
            m.display,
            Drawing {
                art: Art::Playbar,
                bounds: PLAYBAR.into(),
            },
            None,
            Content::Level,
        );
        let Readout::Level { numeral, .. } = full.readout else {
            unreachable!("a Level display has a level readout");
        };
        assert_eq!(numeral.width, px(88.));
        assert!(near(full.art.visible.right(), 148.));
        assert!(near(full.art.square, 141.97));
    }

    #[test]
    fn message_column_starts_16_right_of_the_picture() {
        let m = metrics(window(320., 540.));
        let full = display_layout(
            m.dw,
            m.display,
            Drawing {
                art: Art::Generic,
                bounds: [48.8, 28.0, 111.2, 128.0].into(),
            },
            None,
            Content::Message,
        );
        let Readout::Message(column) = full.readout else {
            unreachable!("a Message display has a message column");
        };
        assert_eq!(column.origin.x, full.art.visible.right() + px(16.));
        assert_eq!(column.right(), m.dw - px(16.));
    }

    /// design.md section 5.2: the member's visible left at `x + 0.58 w`, bottom `min(14, 0.35 h)`
    /// above the leader's, square `0.52 S`.
    #[test]
    fn grouped_member_sits_behind_and_right_of_the_leader() {
        let leader = place(PLAYBAR.into(), px(180.), point(px(14.), px(70.)));
        let member = behind(&leader, ONE_SL.into());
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

    #[test]
    fn fit_centres_the_visible_drawing_and_honours_the_cap() {
        let area = bounds_at(9., 9., 74., 40.);
        let fitted = fit(ONE_SL.into(), area, Some(px(30.)));
        assert_eq!(fitted.square, px(30.));
        assert!(near(fitted.visible.center().x, f32::from(area.center().x)));
        assert!(near(fitted.visible.center().y, f32::from(area.center().y)));
        let uncapped = fit(ONE_SL.into(), area, None);
        assert!(near(uncapped.visible.size.height, 40.));
    }

    proptest! {
        /// The main screen's rows sum to the window height exactly, and the display stays in
        /// DMIN..=DMAX + 1 until the part that gives way or grows last hits its limit.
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

        /// The full display's picture, whatever its drawing, ends 14 left of the readout column:
        /// the numeral box or the widest caption under it, whichever is wider.
        #[test]
        fn picture_stays_clear_of_the_readout(
            w in 300u16..=380,
            h in 420u16..=600,
            (x0, x1) in (0f32..150.).prop_flat_map(|x0| (Just(x0), x0 + 10. ..=160.)),
            (y0, y1) in (0f32..150.).prop_flat_map(|y0| (Just(y0), y0 + 10. ..=160.)),
        ) {
            let m = metrics(window(f32::from(w), f32::from(h)));
            let drawing = Drawing { art: Art::Generic, bounds: [x0, y0, x1, y1].into() };
            let full = display_layout(m.dw, m.display, drawing, None, Content::Level);
            let Readout::Level { numeral, .. } = full.readout else {
                unreachable!("a Level display has a level readout");
            };
            let column = numeral.right - numeral.width.max(CAPTION_BOX);
            prop_assert!(
                full.art.visible.right() + px(14.) <= column + px(0.01),
                "{w}x{h}: picture ends at {} but the readout starts at {column}",
                full.art.visible.right()
            );
        }

        /// The title row's header starts right of the traffic lights and ends 6 clear of the
        /// equalizer, whose ink ends 14 from the right edge as the lights start 14 from the left;
        /// all of it inside the strip.
        #[test]
        fn title_row_clears_the_traffic_lights_and_the_equalizer(w in 300u16..=380) {
            let width = px(f32::from(w));
            let row = title_row(width);
            let glyph_left = row.equalizer.left() + (row.equalizer.size.width - EQUALIZER_GLYPH) / 2.;
            prop_assert!(row.header.left() >= px(76.), "the name runs into the traffic lights");
            prop_assert!(row.header.right() + px(6.) <= row.equalizer.left());
            prop_assert!(row.header.size.width >= px(140.), "{w}: header {}", row.header.size.width);
            let ink_right = glyph_left + EQUALIZER_GLYPH - EQUALIZER_GLYPH / 24.;
            prop_assert!((ink_right - (width - px(14.))).abs() < px(0.01));
            prop_assert_eq!(row.header_wide.right(), glyph_left + EQUALIZER_GLYPH);
            prop_assert!(row.equalizer.top() >= px(0.) && row.equalizer.bottom() <= TITLE_STRIP);
        }

        /// Every Sound page a room can have fits the display's body, and the screen it makes
        /// still fills the window: the keys and the tray give way, not below 48 and 64, and the
        /// body never shrinks. A home theatre is never a stereo pair, so it has no balance; the
        /// tallest page is a Playbar with a Sub.
        #[test]
        fn every_sound_page_fits(
            w in 300u16..=380,
            h in 420u16..=600,
            (home_theatre, balance) in prop_oneof![Just((false, false)), Just((false, true)), Just((true, false))],
            sub in any::<bool>(),
        ) {
            let m = metrics(window(f32::from(w), f32::from(h)));
            let shape = PageShape { home_theatre, balance, sub };
            let layout = page_layout(&m, shape);
            let p = layout.metrics;
            let (above, below) = (
                layout.page_y - TITLE_STRIP,
                TITLE_STRIP + p.display - layout.page_y - layout.need,
            );
            prop_assert!(
                above >= px(4.) && below >= px(14.) && (above - below).abs() < px(14.01),
                "{w}x{h} {shape:?}: {above} above and {below} below the page is not centred"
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
