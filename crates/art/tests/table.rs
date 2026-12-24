use rstest::rstest;
use sone_art::{Art, ArtFile, VIEWBOX};
use strum::VariantArray as _;

const ART_BUDGET_BYTES: usize = 250_000;

#[derive(Clone, Copy, Debug)]
enum Variant {
    Regular,
    Small,
}

impl Variant {
    const fn of(self, file: &ArtFile) -> &'static [u8] {
        match self {
            Self::Regular => file.svg,
            Self::Small => file.small_svg,
        }
    }
}

#[track_caller]
#[expect(
    clippy::expect_used,
    reason = "the lint only excuses test functions, not their helpers"
)]
fn text(variant: Variant, art: Art) -> &'static str {
    std::str::from_utf8(variant.of(art.file())).expect("an SVG is UTF-8")
}

#[rstest]
#[case::five(Art::Five, Art::FivePair)]
#[case::one_sl(Art::OneSl, Art::OneSlPair)]
#[case::play1(Art::Play1, Art::Play1Pair)]
#[case::generic(Art::Generic, Art::GenericPair)]
fn pair_is_wider_for_its_height_than_its_single(#[case] single: Art, #[case] pair: Art) {
    const WIDER_AT_LEAST: f32 = 1.5;
    let aspect = |art: Art| {
        let bounds = art.file().bounds;
        bounds.width() / bounds.height()
    };
    assert!(
        aspect(pair) >= WIDER_AT_LEAST * aspect(single),
        "{pair:?}: aspect {}, {single:?}: aspect {}",
        aspect(pair),
        aspect(single),
    );
}

#[rstest]
fn bounds_lie_inside_the_canvas(
    #[values(
        Art::Five,
        Art::FivePair,
        Art::OneSl,
        Art::OneSlPair,
        Art::Play1,
        Art::Play1Pair,
        Art::Playbar,
        Art::Sub,
        Art::Generic,
        Art::GenericPair
    )]
    art: Art,
) {
    let bounds = art.file().bounds;
    assert!(
        0.0 <= bounds.x0 && bounds.x0 < bounds.x1 && bounds.x1 <= VIEWBOX,
        "{art:?}: {bounds:?}"
    );
    assert!(
        0.0 <= bounds.y0 && bounds.y0 < bounds.y1 && bounds.y1 <= VIEWBOX,
        "{art:?}: {bounds:?}"
    );
}

#[rstest]
fn svg_is_a_160_unit_canvas_without_text(
    #[values(
        Art::Five,
        Art::FivePair,
        Art::OneSl,
        Art::OneSlPair,
        Art::Play1,
        Art::Play1Pair,
        Art::Playbar,
        Art::Sub,
        Art::Generic,
        Art::GenericPair
    )]
    art: Art,
    #[values(Variant::Regular, Variant::Small)] variant: Variant,
) {
    let svg = text(variant, art);
    assert!(
        svg.starts_with("<svg"),
        "{art:?} {variant:?} starts {:?}",
        &svg[..svg.len().min(16)]
    );
    assert!(
        svg.contains(r#"viewBox="0 0 160 160""#),
        "{art:?} {variant:?} has another viewBox"
    );
    assert!(
        svg.contains(r#"width="160" height="160""#),
        "{art:?} {variant:?} has another size"
    );
    assert!(!svg.contains("<text"), "{art:?} {variant:?} has text");
}

#[rstest]
fn small_variant_has_no_perforation(
    #[values(
        Art::Five,
        Art::FivePair,
        Art::OneSl,
        Art::OneSlPair,
        Art::Play1,
        Art::Play1Pair,
        Art::Playbar,
        Art::Sub,
        Art::Generic,
        Art::GenericPair
    )]
    art: Art,
) {
    assert!(!text(Variant::Small, art).contains("<pattern"));
}

#[rstest]
fn all_svgs_fit_the_art_budget() {
    let total: usize = Art::VARIANTS
        .iter()
        .map(|art| art.file().svg.len() + art.file().small_svg.len())
        .sum();
    assert!(
        total <= ART_BUDGET_BYTES,
        "{total} bytes of SVG, budget {ART_BUDGET_BYTES}"
    );
}
