//! Speaker drawings and where each sits in its viewBox.
//!
//! Every drawing is a 160 x 160 SVG in two variants: the regular one, and a small one with no
//! grille perforation (it shimmers under 2 device px per dot), no blur wider than 1 unit and
//! thicker hairlines, for a canvas drawn under [`SMALL_BELOW_PT`]. Both share one layout record,
//! so a picture keeps its place when the variant swaps.
//!
//! A stereo pair of a speaker that can pair is `<stem>-pair` (`one-sl-pair`): two of that
//! drawing side by side. The Five, One SL, Play:1 and generic speaker each have one.
//!
//! The SVGs and the table in `generated.rs` are written by `tools/art/gen.py`; change the
//! script and run it again rather than editing either.

mod generated;

pub use generated::ART;

/// One speaker drawing: the regular and small SVGs and where the drawing sits in its 160 x 160 viewBox.
#[derive(Clone, Copy, Debug)]
pub struct ArtFile {
    /// The drawing's name, `five-pair`; also the asset file stem.
    pub stem: &'static str,
    /// The SVG to draw at [`SMALL_BELOW_PT`] or more.
    pub svg: &'static [u8],
    /// The SVG to draw under [`SMALL_BELOW_PT`].
    pub small_svg: &'static [u8],
    /// `x0, y0, x1, y1` of the visible drawing, in viewBox units.
    pub bounds: [f32; 4],
    /// `cx, cy, rx, ry` of the floor ellipse the drawing stands on, in viewBox units.
    pub floor: [f32; 4],
}

/// Find the drawing named `stem`, if there is one.
#[must_use]
pub fn by_stem(stem: &str) -> Option<&'static ArtFile> {
    ART.iter().find(|art| art.stem == stem)
}

/// The side of every drawing's square viewBox.
pub const VIEWBOX: f32 = 160.0;

/// Draw `small_svg` when the 160-unit canvas is drawn smaller than this many points.
pub const SMALL_BELOW_PT: f32 = 96.0;
