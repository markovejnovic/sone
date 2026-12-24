use super::{
    Anchor, DISPLAY_MIN, Drawing, LevelLayout, Metrics, Numeral, PageLayout, PageShape, Pixels,
    TITLE_STRIP, TRAY_GAP, fit, position_page,
};
use crate::vm::{Page, Phase, Vm};
use gpui::{Bounds, point, px, size};

/// Puts the volume over the picture where the display is tall enough for both.
pub(super) fn stacked(mut layout: LevelLayout, width: Pixels, drawing: Drawing) -> LevelLayout {
    let body = layout.body;
    let height = body.height;
    if height < (width * 0.55).max(px(224.)) {
        return layout;
    }
    let digits = (width * 0.36).min(height * 0.32).min(px(144.)).round();
    let gap = (height * 0.08).clamp(px(32.), px(56.));
    let available = size(width - px(44.), height - digits - gap - px(32.));
    let area = Bounds::new(point(px(22.), body.top), available);
    let art = fit(drawing.bounds, area, Some(px(352.)));
    let group = digits + gap + art.visible.size.height;
    let top = body.top + (height - group) / 2.;
    let numeral_w = (digits * 1.22).round();
    layout.numeral = Numeral {
        centered: true,
        size: digits,
        hundred: (digits * 0.8).round(),
        width: numeral_w,
        right: (width + numeral_w) / 2.,
        top,
        caption_top: top + digits + px(2.),
    };
    layout.art = super::place(
        drawing.bounds,
        art.square,
        point(art.visible.left(), top + digits + gap),
    );
    layout
}

#[must_use]
pub fn inline_sound(m: &Metrics, vm: &Vm) -> Option<(PageLayout, Pixels)> {
    let current = vm.current.as_ref()?;
    if vm.phase != Phase::Ready || current.offline() {
        return None;
    }
    let shape = PageShape::of(current, Page::Sound)?;
    let page = position_page(m, shape, Anchor::Bottom);
    let height = page.page_y - TITLE_STRIP - TRAY_GAP;
    (height >= DISPLAY_MIN).then_some((page, height))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    use crate::{
        fixtures::Fixture,
        layout::{ArtBounds, level_layout, metrics},
        vm::Art,
    };

    fn layout(w: f32, h: f32) -> (LevelLayout, LevelLayout) {
        let m = metrics(size(px(w), px(h)));
        let speaker = Drawing {
            art: Art::Playbar,
            bounds: ArtBounds::new(9., 48., 151., 104.),
        };
        let original = level_layout(m.dw, m.display, speaker);
        (original, stacked(original, m.dw, speaker))
    }

    #[rstest]
    fn tall_phone_centers_number_over_speaker() {
        let (original, tall) = layout(412., 840.);
        let numeral = tall.numeral;
        assert_eq!(tall.ruler, original.ruler);
        assert_eq!(numeral.right - numeral.width / 2., px(194.));
        assert!(numeral.caption_top + px(14.) < tall.art.visible.top());
        assert!((tall.art.visible.center().x - px(194.)).abs() < px(0.01));
        assert!(tall.art.visible.bottom() <= tall.body.top + tall.body.height);
    }

    #[rstest]
    fn short_phone_keeps_side_by_side() {
        let (original, compact) = layout(360., 515.);
        assert_eq!(compact, original);
    }

    #[rstest]
    fn phone_fits_tone_controls_below_the_stacked_readout(
        #[values(Fixture::Main, Fixture::SoundBedroom, Fixture::SoundKitchen)] fixture: Fixture,
    ) {
        let m = metrics(size(px(412.), px(840.)));
        let Some((page, height)) = inline_sound(&m, &fixture.vm()) else {
            unreachable!()
        };
        let speaker = Drawing {
            art: Art::Playbar,
            bounds: ArtBounds::new(9., 48., 151., 104.),
        };
        let stacked = stacked(level_layout(m.dw, height, speaker), m.dw, speaker);
        assert!(stacked.numeral.centered);
        assert!(page.page_y + page.page_h < m.tray_y());
    }

    #[rstest]
    #[case::too_short(Fixture::Main, (850., 360.))]
    #[case::offline(Fixture::Offline, (412., 840.))]
    fn inline_sound_requires_enough_room_and_an_online_speaker(
        #[case] fixture: Fixture,
        #[case] (w, h): (f32, f32),
    ) {
        assert_eq!(
            inline_sound(&metrics(size(px(w), px(h))), &fixture.vm()),
            None
        );
    }

    #[rstest]
    fn sound_ends_above_rooms_for_each_speaker(
        #[values(PageShape::HOME_THEATRE | PageShape::SUB, PageShape::empty())] shape: PageShape,
    ) {
        let m = metrics(size(px(412.), px(840.)));
        let page = position_page(&m, shape, Anchor::Bottom);
        assert_eq!(page.page_y + page.page_h, TITLE_STRIP + m.display - px(14.));
    }
}
