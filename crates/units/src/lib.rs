//! The scales a Sonos player measures sound on.

use derive_more::{Display, From, Neg};
use nutype::nutype;

/// A whole number that stays between two ends.
pub trait Ranged: Copy + PartialEq + Into<i16> + 'static {
    const MIN: Self;
    const MAX: Self;

    /// The nearest value in range.
    #[must_use]
    fn clamped(value: i32) -> Self;

    /// How far along the scale the value sits, `0.0` to `1.0`.
    #[must_use]
    fn fraction(self) -> f32 {
        let (min, max): (i16, i16) = (Self::MIN.into(), Self::MAX.into());
        f32::from(self.into() - min) / f32::from(max - min)
    }
}

// rustfmt indents the attribute further on every run.
#[rustfmt::skip]
macro_rules! ranged {
    ($(#[$doc:meta])* $name:ident($inner:ty), $min:literal, $max:literal) => {
        $(#[$doc])*
        #[nutype(
            const_fn,
            validate(greater_or_equal = $min, less_or_equal = $max),
            derive(Clone, Copy, Debug, Display, PartialEq, Eq, Hash, PartialOrd, Ord)
        )]
        pub struct $name($inner);

        impl $name {
            pub const MIN: Self = Self::literal($min);
            pub const MAX: Self = Self::literal($max);
            pub const ZERO: Self = Self::literal(0);

            const fn literal(value: $inner) -> Self {
                match Self::try_new(value) {
                    Ok(value) => value,
                    Err(_) => unreachable!(),
                }
            }

            /// The nearest value in range.
            #[must_use]
            pub fn clamped(value: i32) -> Self {
                <$inner>::try_from(value.clamp($min, $max))
                    .ok()
                    .and_then(|value| Self::try_new(value).ok())
                    .unwrap_or(Self::ZERO)
            }
        }

        impl Ranged for $name {
            const MIN: Self = Self::MIN;
            const MAX: Self = Self::MAX;

            fn clamped(value: i32) -> Self {
                Self::clamped(value)
            }
        }

        impl From<$name> for i16 {
            fn from(value: $name) -> Self {
                value.into_inner().into()
            }
        }

        impl From<$name> for i32 {
            fn from(value: $name) -> Self {
                value.into_inner().into()
            }
        }
    };
}

ranged!(
    /// How loud a room or group plays, `0` to `100`.
    Volume(u8),
    0,
    100
);
ranged!(
    /// Bass, treble or balance, `-10` to `10`.
    Tone(i8),
    -10,
    10
);
ranged!(
    /// How loud a sub or a pair of surrounds plays against its room, `-15` to `15`.
    Level(i8),
    -15,
    15
);

/// How far to turn a volume, up when positive.
#[derive(Clone, Copy, Debug, Display, From, Neg, PartialEq, Eq, Hash)]
pub struct VolumeStep(pub i16);

impl VolumeStep {
    #[must_use]
    pub const fn saturating_add(self, other: Self) -> Self {
        Self(self.0.saturating_add(other.0))
    }
}

impl Volume {
    #[must_use]
    pub fn saturating_step(self, by: VolumeStep) -> Self {
        Self::clamped(i32::from(self) + i32::from(by.0))
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case::inside(40, 3, 43)]
    #[case::stops_at_the_top(99, 5, 100)]
    #[case::stops_at_the_bottom(2, -5, 0)]
    #[case::widest_step(0, i16::MAX, 100)]
    fn volume_steps_stay_in_range(#[case] from: u8, #[case] by: i16, #[case] to: u8) {
        let stepped = Volume::try_new(from)
            .unwrap()
            .saturating_step(VolumeStep(by));
        assert_eq!(stepped, Volume::try_new(to).unwrap());
    }

    #[rstest]
    #[case::silent(Volume::ZERO.fraction(), 0.)]
    #[case::centre(Tone::ZERO.fraction(), 0.5)]
    #[case::loudest(Level::MAX.fraction(), 1.)]
    fn fraction_runs_the_whole_scale(#[case] fraction: f32, #[case] expected: f32) {
        assert!((fraction - expected).abs() < f32::EPSILON);
    }

    #[rstest]
    #[case::below(-11, Tone::MIN)]
    #[case::inside(-10, Tone::MIN)]
    #[case::centre(0, Tone::ZERO)]
    #[case::above(i32::MAX, Tone::MAX)]
    fn clamping_takes_the_nearest_value(#[case] value: i32, #[case] tone: Tone) {
        assert_eq!(Tone::clamped(value), tone);
    }
}
