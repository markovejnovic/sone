//! Box shadows written with the design's numbers (design.md section 5, CSS `box-shadow`).
//!
//! CSS blurs a shadow with a Gaussian of sigma `blur / 2`; GPUI 0.3's blur radius *is* the sigma,
//! so the same number draws twice as soft and, for a glow, half as strong (the floor pool and
//! the LED halo read faint in the first GPUI probe for this reason). Every shadow dial draws
//! goes through here and is halved once, so the numbers in the design table can be copied as
//! they are and the result matches the mockups.

use gpui::{BoxShadow, Hsla, px};

/// GPUI's blur radius for a CSS blur of `blur` points.
fn sigma(blur: f32) -> gpui::Pixels {
    px(blur / 2.)
}

/// `(x, y) blur colour`: a drop shadow outside the element.
#[must_use]
pub fn outer(x: f32, y: f32, blur: f32, colour: Hsla) -> BoxShadow {
    BoxShadow::new(px(x), px(y), colour).blur_radius(sigma(blur))
}

/// `inset (x, y) blur colour`: a shadow inside the element.
#[must_use]
pub fn inner(x: f32, y: f32, blur: f32, colour: Hsla) -> BoxShadow {
    outer(x, y, blur, colour).inset()
}

/// `inset (0, 0) spread width colour`: a hairline just inside the edge.
#[must_use]
pub fn ring(width: f32, colour: Hsla) -> BoxShadow {
    BoxShadow::new(px(0.), px(0.), colour)
        .spread_radius(px(width))
        .inset()
}

/// `(0, 0) blur spread colour`: a glow around the element (a halo, a focus ring, the pool).
#[must_use]
pub fn glow(blur: f32, spread: f32, colour: Hsla) -> BoxShadow {
    BoxShadow::new(px(0.), px(0.), colour)
        .blur_radius(sigma(blur))
        .spread_radius(px(spread))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::black;
    use rstest::rstest;

    #[rstest]
    #[case::key_shadow(outer(0., 2., 5., black()), 2.5)]
    #[case::pressed(inner(0., 1.5, 3., black()), 1.5)]
    #[case::halo(glow(6., 0., black()), 3.)]
    #[case::hairline(ring(0.5, black()), 0.)]
    fn css_blur_becomes_half_the_sigma(#[case] shadow: BoxShadow, #[case] expected: f32) {
        assert_eq!(shadow.blur_radius, px(expected));
    }
}
