use gpui::{BoxShadow, Hsla, px};

fn sigma(blur: f32) -> gpui::Pixels {
    px(blur / 2.)
}

#[must_use]
pub fn outer(x: f32, y: f32, blur: f32, colour: Hsla) -> BoxShadow {
    BoxShadow::new(px(x), px(y), colour).blur_radius(sigma(blur))
}

#[must_use]
pub fn inner(x: f32, y: f32, blur: f32, colour: Hsla) -> BoxShadow {
    outer(x, y, blur, colour).inset()
}

#[must_use]
pub fn ring(width: f32, colour: Hsla) -> BoxShadow {
    BoxShadow::new(px(0.), px(0.), colour)
        .spread_radius(px(width))
        .inset()
}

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
