//! The drawing table: every stem resolves, sits inside its canvas, and embeds two plain SVGs.

use dial_art::{ART, ArtFile, VIEWBOX, by_stem};
use rstest::rstest;

const STEMS: [&str; 10] = [
    "five",
    "five-pair",
    "one-sl",
    "one-sl-pair",
    "play1",
    "play1-pair",
    "playbar",
    "sub",
    "generic",
    "generic-pair",
];

/// Every embedded SVG together, both variants (architecture.md 8 plans about 110 KB regular).
const ART_BUDGET_BYTES: usize = 250_000;

#[derive(Clone, Copy, Debug)]
enum Variant {
    Regular,
    Small,
}

impl Variant {
    const fn of(self, art: &ArtFile) -> &'static [u8] {
        match self {
            Self::Regular => art.svg,
            Self::Small => art.small_svg,
        }
    }
}

#[track_caller]
#[expect(
    clippy::panic,
    reason = "a test helper: a missing drawing fails the test"
)]
fn drawing(stem: &str) -> &'static ArtFile {
    by_stem(stem).unwrap_or_else(|| panic!("no drawing for {stem:?}"))
}

#[track_caller]
#[expect(
    clippy::expect_used,
    reason = "a test helper: an SVG that is not UTF-8 fails the test"
)]
fn text(variant: Variant, stem: &str) -> &'static str {
    std::str::from_utf8(variant.of(drawing(stem))).expect("an SVG is UTF-8")
}

#[rstest]
fn every_stem_resolves_to_its_drawing(
    #[values(
        "five",
        "five-pair",
        "one-sl",
        "one-sl-pair",
        "play1",
        "play1-pair",
        "playbar",
        "sub",
        "generic",
        "generic-pair"
    )]
    stem: &str,
) {
    assert_eq!(drawing(stem).stem, stem);
}

/// A stereo pair is `<single>-pair`, two of the single side by side, for every model that pairs;
/// a pair drawn as one speaker hides that the room is two.
#[rstest]
fn pair_is_wider_for_its_height_than_its_single(
    #[values("five", "one-sl", "play1", "generic")] single: &str,
) {
    // Two speakers and a gap: at least half again as wide for its height as one speaker.
    const WIDER_AT_LEAST: f32 = 1.5;
    let aspect = |art: &ArtFile| {
        let [x0, y0, x1, y1] = art.bounds;
        (x1 - x0) / (y1 - y0)
    };
    let pair = drawing(&format!("{single}-pair"));
    assert!(
        aspect(pair) >= WIDER_AT_LEAST * aspect(drawing(single)),
        "{}: aspect {}, {single}: aspect {}",
        pair.stem,
        aspect(pair),
        aspect(drawing(single)),
    );
}

#[rstest]
#[case::grouped_rooms_compose_two_drawings("group")]
#[case::model_number_is_not_a_stem("S24")]
#[case::empty("")]
fn unknown_stems_resolve_to_nothing(#[case] stem: &str) {
    assert!(by_stem(stem).is_none());
}

#[rstest]
fn table_holds_each_stem_once() {
    let mut stems: Vec<_> = ART.iter().map(|art| art.stem).collect();
    stems.sort_unstable();
    let mut expected = STEMS.to_vec();
    expected.sort_unstable();
    assert_eq!(stems, expected);
}

#[rstest]
fn bounds_and_floor_lie_inside_the_canvas_with_the_floor_under_the_drawing(
    #[values(
        "five",
        "five-pair",
        "one-sl",
        "one-sl-pair",
        "play1",
        "play1-pair",
        "playbar",
        "sub",
        "generic",
        "generic-pair"
    )]
    stem: &str,
) {
    let art = drawing(stem);
    let [x0, y0, x1, y1] = art.bounds;
    let [cx, cy, rx, ry] = art.floor;
    assert!(
        0.0 <= x0 && x0 < x1 && x1 <= VIEWBOX,
        "{stem}: bounds x {x0}..{x1}"
    );
    assert!(
        0.0 <= y0 && y0 < y1 && y1 <= VIEWBOX,
        "{stem}: bounds y {y0}..{y1}"
    );
    assert!(rx > 0.0 && ry > 0.0, "{stem}: floor radii {rx}, {ry}");
    assert!(
        x0 <= cx - rx && cx + rx <= x1,
        "{stem}: floor x {}..{} is wider than the drawing, {x0}..{x1}",
        cx - rx,
        cx + rx,
    );
    assert!(
        f32::midpoint(y0, y1) < cy && cy + ry <= y1,
        "{stem}: floor y {}..{} is not under the drawing, {y0}..{y1}",
        cy - ry,
        cy + ry,
    );
}

#[rstest]
fn svg_is_a_160_unit_canvas_without_text(
    #[values(
        "five",
        "five-pair",
        "one-sl",
        "one-sl-pair",
        "play1",
        "play1-pair",
        "playbar",
        "sub",
        "generic",
        "generic-pair"
    )]
    stem: &str,
    #[values(Variant::Regular, Variant::Small)] variant: Variant,
) {
    let svg = text(variant, stem);
    assert!(
        svg.starts_with("<svg"),
        "{stem} {variant:?} starts {:?}",
        &svg[..svg.len().min(16)]
    );
    assert!(
        svg.contains(r#"viewBox="0 0 160 160""#),
        "{stem} {variant:?} has another viewBox"
    );
    assert!(
        svg.contains(r#"width="160" height="160""#),
        "{stem} {variant:?} has another size"
    );
    assert!(!svg.contains("<text"), "{stem} {variant:?} has text");
}

#[rstest]
fn small_variant_has_no_perforation(
    #[values(
        "five",
        "five-pair",
        "one-sl",
        "one-sl-pair",
        "play1",
        "play1-pair",
        "playbar",
        "sub",
        "generic",
        "generic-pair"
    )]
    stem: &str,
) {
    assert!(!text(Variant::Small, stem).contains("<pattern"));
}

#[rstest]
fn all_svgs_fit_the_art_budget() {
    let total: usize = ART
        .iter()
        .map(|art| art.svg.len() + art.small_svg.len())
        .sum();
    assert!(
        total <= ART_BUDGET_BYTES,
        "{total} bytes of SVG, budget {ART_BUDGET_BYTES}"
    );
}
