//! The pictures of the speakers.

mod files;

use strum::{IntoStaticStr, VariantArray};

/// The side of the square canvas every drawing uses.
pub const VIEWBOX: f32 = 160.0;

/// Below this side, in points, the small drawing reads better.
pub const SMALL_BELOW_PT: f32 = 96.0;

/// A speaker, or a pair of them, that has a drawing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, IntoStaticStr, VariantArray)]
#[strum(serialize_all = "kebab-case", const_into_str)]
pub enum Art {
    Five,
    FivePair,
    OneSl,
    OneSlPair,
    Play1,
    Play1Pair,
    Playbar,
    Sub,
    Generic,
    GenericPair,
}

impl Art {
    #[must_use]
    pub const fn sits_low(self) -> bool {
        match self {
            Self::Playbar | Self::FivePair => true,
            Self::Five
            | Self::OneSl
            | Self::OneSlPair
            | Self::Play1
            | Self::Play1Pair
            | Self::Sub
            | Self::Generic
            | Self::GenericPair => false,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ArtFile {
    pub svg: &'static [u8],
    /// The same drawing without the detail that blurs at a small size.
    pub small_svg: &'static [u8],
    pub bounds: ArtBounds,
}

/// The part of the canvas a drawing covers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArtBounds {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl ArtBounds {
    #[must_use]
    pub const fn new(x0: f32, y0: f32, x1: f32, y1: f32) -> Self {
        Self { x0, y0, x1, y1 }
    }

    #[must_use]
    pub const fn width(self) -> f32 {
        self.x1 - self.x0
    }

    #[must_use]
    pub const fn height(self) -> f32 {
        self.y1 - self.y0
    }
}
