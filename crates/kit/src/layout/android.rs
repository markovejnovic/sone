use super::{
    DISPLAY_MIN, DisplayLayout, Drawing, Metrics, PageLayout, PageShape, Pixels, Readout,
    TITLE_STRIP, TRAY_GAP, fit, position_page,
};
use crate::vm::{Page, Phase, Vm};
use gpui::{Bounds, point, px, size};

pub(super) fn display(mut layout: DisplayLayout, width: Pixels, drawing: Drawing) -> DisplayLayout {
    let height = layout.body_height;
    if height < (width * 0.55).max(px(224.)) {
        return layout;
    }
    let Readout::Level {
        ref mut numeral, ..
    } = layout.readout
    else {
        return layout;
    };
    let digits = (width * 0.36).min(height * 0.32).min(px(144.)).round();
    let gap = (height * 0.08).clamp(px(32.), px(56.));
    let available = size(width - px(44.), height - digits - gap - px(32.));
    let area = Bounds::new(point(px(22.), layout.body_top), available);
    let art = fit(drawing.bounds, area, Some(px(352.)));
    let group = digits + gap + art.visible.size.height;
    let top = layout.body_top + (height - group) / 2.;
    numeral.centered = true;
    numeral.size = digits;
    numeral.hundred = (digits * 0.8).round();
    numeral.width = (digits * 1.22).round();
    numeral.right = (width + numeral.width) / 2.;
    numeral.top = top;
    numeral.caption_top = top + digits + px(2.);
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
    if vm.phase != Phase::Ready || !current.equalizer {
        return None;
    }
    let shape = PageShape::of(current, Page::Sound)?;
    let page = position_page(m, shape, true);
    let height = page.page_y - TITLE_STRIP - TRAY_GAP;
    (height >= DISPLAY_MIN).then_some((page, height))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        layout::{Content, display_layout, metrics},
        vm::Art,
    };

    fn layout(w: f32, h: f32) -> (DisplayLayout, DisplayLayout) {
        let m = metrics(size(px(w), px(h)));
        let speaker = Drawing {
            art: Art::Playbar,
            bounds: [9., 48., 151., 104.].into(),
        };
        let original = display_layout(m.dw, m.display, speaker, None, Content::Level);
        (original, display(original, m.dw, speaker))
    }

    #[test]
    fn tall_phone_centers_number_over_speaker() {
        let (original, tall) = layout(412., 840.);
        let Readout::Level { numeral, ruler, .. } = tall.readout else {
            unreachable!()
        };
        let Readout::Level { ruler: before, .. } = original.readout else {
            unreachable!()
        };
        assert_eq!(ruler, before);
        assert_eq!(numeral.right - numeral.width / 2., px(194.));
        assert!(numeral.caption_top + px(14.) < tall.art.visible.top());
        assert!((tall.art.visible.center().x - px(194.)).abs() < px(0.01));
        assert!(tall.art.visible.bottom() <= tall.body_top + tall.body_height);
    }

    #[test]
    fn short_phone_keeps_side_by_side() {
        let (original, compact) = layout(360., 515.);
        assert_eq!(compact, original);
    }

    #[test]
    fn phone_fits_tone_controls_below_the_stacked_readout() {
        let m = metrics(size(px(412.), px(840.)));
        for fixture in ["main", "soundBedroom", "soundKitchen"] {
            let Some(vm) = crate::fixtures::fixture(fixture) else {
                unreachable!()
            };
            let Some((page, height)) = inline_sound(&m, &vm) else {
                unreachable!()
            };
            let speaker = Drawing {
                art: Art::Playbar,
                bounds: [9., 48., 151., 104.].into(),
            };
            let stacked = display(
                display_layout(m.dw, height, speaker, None, Content::Level),
                m.dw,
                speaker,
            );
            assert!(matches!(stacked.readout, Readout::Level { numeral, .. } if numeral.centered));
            assert!(page.page_y + page.page_h < m.tray_y());
        }
    }

    #[test]
    fn inline_sound_requires_enough_room_and_an_online_speaker() {
        let Some(vm) = crate::fixtures::fixture("main") else {
            unreachable!()
        };
        assert!(inline_sound(&metrics(size(px(850.), px(360.))), &vm).is_none());
        let Some(offline) = crate::fixtures::fixture("offline") else {
            unreachable!()
        };
        assert!(inline_sound(&metrics(size(px(412.), px(840.))), &offline).is_none());
    }

    #[test]
    fn sound_ends_above_rooms_for_each_speaker() {
        for home_theatre in [true, false] {
            let m = metrics(size(px(412.), px(840.)));
            let page = position_page(
                &m,
                PageShape {
                    home_theatre,
                    balance: false,
                    sub: home_theatre,
                },
                true,
            );
            assert_eq!(page.page_y + page.page_h, TITLE_STRIP + m.display - px(14.));
        }
    }
}
