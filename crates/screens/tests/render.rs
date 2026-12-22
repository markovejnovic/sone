//! Screens drawn offscreen as dial draws them (CoreText shaping, Metal) and judged by their
//! pixels: where the digits, the caret, a caption, an LED or an ellipsis actually land.
//!
//! Regions come from `dial_kit::layout`, in window points; the test window draws 2 device
//! pixels per point. `DIAL_TEST_SHOTS=<dir>` also writes every frame there as a PNG.

#![expect(
    clippy::panic,
    reason = "a frame without what a test looks for fails it, naming what it found"
)]

use std::sync::Arc;

use dial_kit::{
    fixtures,
    layout::{
        Content, FADER, MARGIN, Metrics, Numeral, PageLayout, PageShape, Readout, TITLE_STRIP,
        display_layout, metrics, page_layout, title_row,
    },
    theme::Theme,
    vm::{Caption, Channel, Current, Line, SourceTag, Vm},
};
use dial_screens::{Screen, bind_keys};
use dial_ui::picture::drawing;
use gpui::{
    AppContext as _, Bounds, Context, FocusHandle, HeadlessAppContext, Hsla, IntoElement, Pixels,
    PlatformTextSystem, Render, Rgba, Window, px, size,
};
use rstest::rstest;

/// Device pixels per point in the test window.
const SCALE: f32 = 2.;
const LONG_TITLE: &str = "An Extraordinarily Long Song Title That Goes On (Remastered 2011)";
const LONG_ARTIST: &str = "The Long Named Orchestra and Friends of the Orchestra";
const LONG_NAME: &str = "Downstairs Living Room";

struct Harness {
    vm: Vm,
    focus: FocusHandle,
}

impl Render for Harness {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        Screen::new(self.vm.clone(), self.focus.clone(), |_, _, _| {})
    }
}

/// A rectangle in window points.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Area {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

impl Area {
    /// `bounds` in window coordinates.
    fn in_window(bounds: Bounds<Pixels>) -> Self {
        let left = f32::from(bounds.origin.x);
        let top = f32::from(bounds.origin.y);
        Self {
            left,
            top,
            right: left + f32::from(bounds.size.width),
            bottom: top + f32::from(bounds.size.height),
        }
    }

    /// `bounds` in the display body's coordinates, in the window.
    fn in_display(bounds: Bounds<Pixels>) -> Self {
        let (x, y) = (f32::from(MARGIN), f32::from(TITLE_STRIP));
        let left = f32::from(bounds.origin.x) + x;
        let top = f32::from(bounds.origin.y) + y;
        Self {
            left,
            top,
            right: left + f32::from(bounds.size.width),
            bottom: top + f32::from(bounds.size.height),
        }
    }

    fn contains(self, (x, y): (f32, f32)) -> bool {
        (self.left..self.right).contains(&x) && (self.top..self.bottom).contains(&y)
    }
}

/// One frame of a light window.
struct Shot {
    rgba: Vec<u8>,
    width: usize,
}

impl Shot {
    #[expect(
        clippy::expect_used,
        reason = "a frame that cannot be drawn fails the test"
    )]
    fn take(name: &str, vm: Vm, (w, h): (f32, f32)) -> Self {
        let text: Arc<dyn PlatformTextSystem> =
            Arc::new(gpui_platform_apple::AppleTextSystem::new());
        let mut cx = HeadlessAppContext::with_platform(
            text,
            Arc::new(()),
            gpui_platform::current_headless_renderer,
        );
        cx.update(|cx| {
            cx.set_global(Theme::dark());
            bind_keys(cx);
        });
        let window = cx
            .open_window(size(px(w), px(h)), |window, cx| {
                cx.new(|cx| {
                    let focus = cx.focus_handle();
                    focus.focus(window, cx);
                    Harness { vm, focus }
                })
            })
            .expect("a headless window opens");
        cx.run_until_parked();
        let image = cx
            .capture_screenshot(window.into())
            .expect("Metal draws the frame");
        if let Some(dir) = std::env::var_os("DIAL_TEST_SHOTS") {
            let path = std::path::Path::new(&dir).join(format!("{name}-{w}x{h}.png"));
            image.save(path).expect("the shot directory is writable");
        }
        let width = usize::try_from(image.width()).expect("a frame is narrower than usize");
        Self {
            rgba: image.into_raw(),
            width,
        }
    }

    /// The window points of every pixel in `area` that `is` picks.
    #[expect(
        clippy::cast_precision_loss,
        reason = "frames are under a thousand points across, exact in f32"
    )]
    fn find(&self, area: Area, is: impl Fn([f32; 3]) -> bool) -> Vec<(f32, f32)> {
        self.rgba
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
            .filter_map(|(i, px)| {
                let at = (
                    (i % self.width) as f32 / SCALE,
                    (i / self.width) as f32 / SCALE,
                );
                let rgb = [px[0], px[1], px[2]].map(f32::from);
                (area.contains(at) && is(rgb)).then_some(at)
            })
            .collect()
    }

    /// The bounds of [`Self::find`], with each pixel's far edges.
    fn ink(&self, area: Area, is: impl Fn([f32; 3]) -> bool) -> Option<Area> {
        bounds_of(&self.find(area, is))
    }
}

fn bounds_of(points: &[(f32, f32)]) -> Option<Area> {
    let first = points.first()?;
    let start = Area {
        left: first.0,
        top: first.1,
        right: first.0,
        bottom: first.1,
    };
    Some(points.iter().fold(start, |at, &(x, y)| Area {
        left: at.left.min(x),
        top: at.top.min(y),
        right: at.right.max(x + 1. / SCALE),
        bottom: at.bottom.max(y + 1. / SCALE),
    }))
}

fn rgb(colour: Hsla) -> [f32; 3] {
    let colour = Rgba::from(colour);
    [colour.r, colour.g, colour.b].map(|c| c * 255.)
}

fn luma([r, g, b]: [f32; 3]) -> f32 {
    0.0722f32.mul_add(b, 0.2126f32.mul_add(r, 0.7152 * g))
}

/// Grey past halfway from `paper` to `ink`: the body of text set in `ink`, dark on light or light
/// on dark.
fn inked(paper: Hsla, ink: Hsla) -> impl Fn([f32; 3]) -> bool {
    let (paper, ink) = (luma(rgb(paper)), luma(rgb(ink)));
    let mid = f32::midpoint(paper, ink);
    move |px| {
        let spread = px.iter().copied().fold(f32::MIN, f32::max)
            - px.iter().copied().fold(f32::MAX, f32::min);
        spread < 40. && (luma(px) < mid) == (ink < paper)
    }
}

/// Within a few steps of `colour`: an LED's or the caret's lit core.
fn near(colour: Hsla) -> impl Fn([f32; 3]) -> bool {
    within(colour, 40.)
}

/// The solid core of glyphs set in `colour`; the darkest grey of a speaker picture is about 70
/// away from `ink`, so digits drawn over a picture are told from it.
fn solid(colour: Hsla) -> impl Fn([f32; 3]) -> bool {
    within(colour, 16.)
}

fn within(colour: Hsla, distance: f32) -> impl Fn([f32; 3]) -> bool {
    let target = rgb(colour);
    move |px| {
        px.iter()
            .zip(target)
            .map(|(a, b)| (a - b) * (a - b))
            .sum::<f32>()
            .sqrt()
            < distance
    }
}

#[expect(clippy::expect_used, reason = "every name passed is a fixture")]
fn fixture(name: &str) -> Vm {
    fixtures::fixture(name).expect("a fixture by that name")
}

#[expect(clippy::expect_used, reason = "every fixture used here has a room")]
const fn current(vm: &mut Vm) -> &mut Current {
    vm.current.as_mut().expect("the fixture has a current room")
}

/// `main` (Living Room at 40) changed by `edit`.
fn main_with(edit: impl FnOnce(&mut Current)) -> Vm {
    let mut vm = fixture("main");
    edit(current(&mut vm));
    vm
}

/// The display's numeral and now-playing line for `vm` on the keypad screen.
#[expect(clippy::expect_used, reason = "every fixture used here has a room")]
fn full_readout(vm: &Vm, (w, h): (f32, f32)) -> (Numeral, Area) {
    let m = metrics(size(px(w), px(h)));
    let art = vm.current.as_ref().expect("a current room").art;
    let layout = display_layout(m.dw, m.display, drawing(art), None, Content::Level);
    let Readout::Level { numeral, line, .. } = layout.readout else {
        unreachable!("a level readout lays out a numeral")
    };
    (numeral, Area::in_display(line))
}

/// The layout of the page `vm` has open, in a window `m` lays out.
#[expect(
    clippy::expect_used,
    reason = "every fixture used here has a room and a page"
)]
fn open_page(vm: &Vm, m: &Metrics) -> PageLayout {
    let current = vm.current.as_ref().expect("a current room");
    page_layout(m, PageShape::of(current, vm.page).expect("a page is open"))
}

/// Where the digits sit: the two-digit box and 12 pt left of it. The layout keeps the picture
/// 14 pt clear of the box (design.md 2.4), so any ink there is the readout's.
fn digits_area(numeral: &Numeral) -> Area {
    /// How far left of the box a readout that overflows it shows.
    const OVERFLOW: f32 = 12.;
    let mut area = Area::in_display(Bounds::new(
        gpui::point(numeral.right - numeral.width, numeral.top),
        size(numeral.width, numeral.size),
    ));
    area.left -= OVERFLOW;
    area.right += 2.;
    area
}

/// Under the digits, down to the now-playing line: the caption's band.
fn caption_area(numeral: &Numeral, line: Area) -> Area {
    let digits = digits_area(numeral);
    Area {
        top: digits.bottom - 2.,
        bottom: line.top - 1.,
        ..digits
    }
}

/// Whether text ends in `…`: the last 3 pt of its ink are one dot on the baseline, not part of
/// a letter.
fn ends_in_an_ellipsis(ink: &[(f32, f32)]) -> bool {
    /// A 13 pt dot is under 2 pt tall; the shortest letter is a 6 pt x-height.
    const DOT_MAX: f32 = 2.5;
    let Some(text) = bounds_of(ink) else {
        return false;
    };
    let tail: Vec<(f32, f32)> = ink
        .iter()
        .copied()
        .filter(|(x, _)| *x >= text.right - 3.)
        .collect();
    bounds_of(&tail).is_some_and(|dot| {
        dot.bottom - dot.top <= DOT_MAX && dot.top > f32::midpoint(text.top, text.bottom)
    })
}

fn typed(digits: &'static str) -> Vm {
    let mut vm = fixture("entry");
    current(&mut vm).level.entry = Some(digits.into());
    vm
}

/// Typing a volume, the caret stands with its foot 0.08 em under the digits' baseline and its
/// top a little under theirs, as the mock sets it (design.md 5.9). A baseline worked out with
/// CoreText's negative descent hangs it a quarter em low.
#[rstest]
#[case::default_size((320., 540.))]
#[case::smallest((300., 480.))]
#[case::largest((380., 660.))]
fn caret_stands_on_the_digits_baseline(#[case] window: (f32, f32)) {
    let vm = fixture("entry");
    let (numeral, _) = full_readout(&vm, window);
    let theme = Theme::dark();
    let shot = Shot::take("caret", vm, window);
    let area = digits_area(&numeral);
    let digits = shot.ink(area, inked(theme.display, theme.ink));
    let caret = shot.ink(area, near(theme.led_on));
    let (Some(digits), Some(caret)) = (digits, caret) else {
        panic!("no digits or no caret in {area:?}: {digits:?} {caret:?}");
    };
    let n = f32::from(numeral.size);
    assert!(
        (caret.bottom - 0.08f32.mul_add(n, digits.bottom)).abs() <= 0.03 * n,
        "caret foot at {}, digits' foot at {} (N {n})",
        caret.bottom,
        digits.bottom
    );
    assert!(
        caret.top >= digits.top && caret.top - digits.top <= 0.1 * n,
        "caret top at {}, digits' top at {} (N {n})",
        caret.top,
        digits.top
    );
}

/// The caption stays where it is under `40`, whatever the numeral shows (design.md 2.4):
/// `GROUP VOLUME` under `100` where it is under `40`, and the `⏎` hint under a typed `100` where
/// it is under a typed `3`.
#[rstest]
#[case::typed_hundred(typed("100"), typed("3"), (320., 540.))]
#[case::typed_hundred_smallest(typed("100"), typed("3"), (300., 480.))]
#[case::hundred(grouped_at(100), grouped_at(40), (320., 540.))]
#[case::hundred_smallest(grouped_at(100), grouped_at(40), (300., 480.))]
#[case::hundred_largest(grouped_at(100), grouped_at(40), (380., 660.))]
fn caption_stays_put(#[case] vm: Vm, #[case] reference: Vm, #[case] window: (f32, f32)) {
    let theme = Theme::dark();
    let (numeral, line) = full_readout(&vm, window);
    let area = caption_area(&numeral, line);
    let caption = |name, vm| {
        Shot::take(name, vm, window)
            .ink(area, inked(theme.display, theme.ink_2))
            .map(|ink| ink.top)
    };
    let before = caption("caption-reference", reference);
    let shown = caption("caption", vm);
    let (Some(before), Some(shown)) = (before, shown) else {
        panic!("no caption in {area:?}: reference {before:?}, here {shown:?}");
    };
    assert!(
        (shown - before).abs() <= 0.5,
        "caption top at {shown}, in the reference at {before}"
    );
}

/// `main` grouped, so the numeral carries `GROUP VOLUME`, at `value`.
fn grouped_at(value: u8) -> Vm {
    main_with(|room| {
        room.level.value = Some(value);
        room.level.caption = Some(Caption::GroupVolume);
    })
}

/// `100`, set or typed, keeps the baseline of `40` and fits the two-digit box the picture is
/// sized around, so it never runs into the picture (design.md 2.4).
#[rstest]
#[case::set((320., 540.), None)]
#[case::set_smallest((300., 480.), None)]
#[case::set_largest((380., 660.), None)]
#[case::typed((320., 540.), Some("100"))]
#[case::typed_smallest((300., 480.), Some("100"))]
#[case::typed_largest((380., 660.), Some("100"))]
fn hundred_fits_the_two_digit_box(#[case] window: (f32, f32), #[case] entry: Option<&'static str>) {
    let reading = |value, entry: Option<&'static str>| {
        main_with(|room| {
            room.level.value = Some(value);
            room.level.entry = entry.map(Into::into);
        })
    };
    let theme = Theme::dark();
    let hundred = reading(100, entry);
    let (numeral, _) = full_readout(&hundred, window);
    // The whole width, so a `1` set too large is seen even where it lands on the picture. The
    // picture's light cap is near `ink` on the dark face, so `100` is what its shot has and
    // the shot of `40` does not.
    let area = Area {
        left: f32::from(MARGIN),
        ..digits_area(&numeral)
    };
    let forty_shot = Shot::take("digits-40", reading(40, None), window);
    let hundred_shot = Shot::take("digits-100", hundred, window);
    let forty = forty_shot.ink(digits_area(&numeral), solid(theme.ink));
    let behind = forty_shot.find(area, solid(theme.ink));
    let hundred: Vec<(f32, f32)> = hundred_shot
        .find(area, solid(theme.ink))
        .into_iter()
        .filter(|at| !behind.contains(at))
        .collect();
    let (Some(forty), Some(hundred)) = (forty, bounds_of(&hundred)) else {
        panic!("no digits in {area:?}: 40 {forty:?}, 100 {hundred:?}");
    };
    let n = f32::from(numeral.size);
    let box_left = f32::from(MARGIN) + f32::from(numeral.right - numeral.width);
    assert!(
        hundred.left >= box_left - 0.5,
        "100 starts at {}, the two-digit box at {box_left}",
        hundred.left
    );
    assert!(
        (hundred.bottom - forty.bottom).abs() <= 0.03 * n,
        "100 stands at {}, 40 at {} (N {n})",
        hundred.bottom,
        forty.bottom
    );
}

/// A title or artist too long for the now-playing line ends in a whole ellipsis, never in a
/// letter cut at the line's edge. The title is Semibold and the rest Regular; ellipsising both
/// as one run measures the title too narrow.
#[rstest]
#[case::tag_smallest(Some(SourceTag::Spotify), LONG_TITLE, (300., 480.))]
#[case::tag_wide_short(Some(SourceTag::AirPlay), LONG_TITLE, (380., 480.))]
#[case::tag_wide_tall(Some(SourceTag::Spotify), LONG_TITLE, (340., 600.))]
#[case::queue(None, LONG_TITLE, (340., 600.))]
#[case::queue_wide_short(None, LONG_TITLE, (380., 480.))]
#[case::queue_mid(None, LONG_TITLE, (360., 620.))]
#[case::long_artist(Some(SourceTag::Spotify), "Midnight City", (320., 540.))]
#[case::long_artist_smallest(None, "Midnight City", (300., 480.))]
fn long_line_ends_in_an_ellipsis(
    #[case] tag: Option<SourceTag>,
    #[case] title: &'static str,
    #[case] window: (f32, f32),
) {
    let theme = Theme::dark();
    let vm = main_with(|room| {
        room.line = Line::Playing {
            tag,
            title: title.into(),
            rest: Some(LONG_ARTIST.into()),
        };
    });
    let (_, line) = full_readout(&vm, window);
    let shot = Shot::take("long-line", vm, window);
    let ink = shot.find(line, inked(theme.display, theme.ink_2));
    assert!(
        ends_in_an_ellipsis(&ink),
        "the line in {line:?} ends in a cut letter: ink to {:?}",
        bounds_of(&ink)
    );
}

/// A title that fits the line with too little room after it for the rest's first letter and `…`
/// shows alone: what follows it is at least that, or nothing, never a lone or clipped `…` that
/// reads as a cut title.
#[rstest]
#[case::ever("Wide Wonderful Wanderings Ever")]
#[case::eve("Wide Wonderful Wanderings Eve")]
#[case::ev("Wide Wonderful Wanderings Ev")]
#[case::e("Wide Wonderful Wanderings E")]
fn a_fitting_title_keeps_the_rest_only_with_a_letter_of_it(#[case] title: &'static str) {
    /// Past the title's solid ink: its last letter's soft edge, short of the rest's leading space.
    const EDGE: f32 = 1.5;
    /// `M…` inked at 13 pt, with room to spare.
    const LETTER_AND_ELLIPSIS: f32 = 14.;
    let window = (320., 540.);
    let theme = Theme::dark();
    let vm = main_with(|room| {
        room.line = Line::Playing {
            tag: Some(SourceTag::Spotify),
            title: title.into(),
            rest: Some("M83 and the Band".into()),
        };
    });
    let (_, line) = full_readout(&vm, window);
    let shot = Shot::take("fitting-title", vm, window);
    let Some(title_ink) = shot.ink(line, solid(theme.ink)) else {
        panic!("no title in {line:?}");
    };
    let after = Area {
        left: title_ink.right + EDGE,
        ..line
    };
    let rest = shot.find(after, inked(theme.display, theme.ink_2));
    let Some(rest) = bounds_of(&rest) else {
        return;
    };
    assert!(
        rest.right - rest.left >= LETTER_AND_ELLIPSIS,
        "{title:?} is followed by {rest:?} alone, not `M…`"
    );
}

/// A grouped room's name in the title row gives up its own letters before `+ Kitchen`, which
/// follows the cut name a space after it: `Downstairs Li… + Kitchen`.
#[rstest]
#[case::smallest((300., 480.))]
#[case::default_size((320., 540.))]
fn header_name_keeps_the_members(#[case] window: (f32, f32)) {
    let mut vm = fixture("grouped");
    current(&mut vm).name = LONG_NAME.into();
    let name_row = Area::in_window(title_row(px(window.0)).header);
    let shot = Shot::take("header-name", vm, window);
    name_then_members(&shot, name_row, 7.5);
}

/// A grouped room's header drops its flags before its name goes under 96 pt (design.md 5.1): the
/// members beside the name never count toward those 96.
#[rstest]
#[case::default_size(&["MUTE", "NIGHT", "SPEECH"], (320., 540.))]
#[case::smallest(&["MUTE", "NIGHT", "SPEECH"], (300., 480.))]
#[case::smallest_night(&["NIGHT"], (300., 480.))]
fn header_flags_give_way_to_the_name(#[case] flags: &[&'static str], #[case] window: (f32, f32)) {
    /// `Living Room` in Semibold at the header's size is about 85 pt; `Living R…` is under 70.
    const WHOLE_NAME: f32 = 80.;
    let theme = Theme::dark();
    let mut vm = fixture("grouped");
    current(&mut vm).flags = flags.iter().map(|flag| (*flag).into()).collect();
    let row = Area::in_window(title_row(px(window.0)).header);
    let shot = Shot::take("header-flags", vm, window);
    let Some(name) = shot.ink(row, solid(theme.ink)) else {
        panic!("no name in {row:?}");
    };
    assert!(
        name.right - name.left >= WHOLE_NAME,
        "the name is cut to {} pt beside {flags:?}",
        name.right - name.left
    );
}

/// The name in `row` ends in the members, Medium `ink-2`, no further after the name's last letter
/// than `space`: a space and the side bearings around it, at the name's size.
fn name_then_members(shot: &Shot, row: Area, space: f32) {
    /// The members' last few points.
    const MEMBERS: f32 = 8.;
    let theme = Theme::dark();
    let ink = shot.find(row, inked(theme.display, theme.ink_2));
    let Some(text) = bounds_of(&ink) else {
        panic!("no name in {row:?}");
    };
    let tail = Area {
        left: text.right - MEMBERS,
        ..row
    };
    let name_ink = shot.find(tail, inked(theme.ink_2, theme.ink));
    assert!(
        name_ink.is_empty(),
        "the name row ends in the name's ink, not the Medium ink-2 members: {:?}",
        bounds_of(&name_ink)
    );
    let widest = widest_gap(&ink);
    assert!(widest <= space, "a {widest} pt gap in the name row");
}

/// The widest run of columns without ink between the first and the last inked column.
fn widest_gap(ink: &[(f32, f32)]) -> f32 {
    let mut columns: Vec<f32> = ink.iter().map(|(x, _)| *x).collect();
    columns.sort_by(f32::total_cmp);
    columns
        .windows(2)
        .map(|pair| pair[1] - pair[0] - 1. / SCALE)
        .fold(0., f32::max)
}

/// A home-theatre room with a sub draws its sub channel row in the last row the layout reserves
/// for the Sound page: the sub's lamp key lit at the right edge (design.md 6.2).
#[rstest]
#[case::default_size((320., 540.))]
#[case::smallest((300., 480.))]
#[case::largest((380., 660.))]
fn sub_row_shows_on_a_home_theatre_sound_page(#[case] window: (f32, f32)) {
    /// A channel row's lamp key, at the right edge of the page.
    const LAMP_W: f32 = 44.;
    let theme = Theme::dark();
    let mut vm = fixture("sound");
    current(&mut vm).sound.sub = Some(Channel {
        on: true,
        level: -3,
    });
    let m = metrics(size(px(window.0), px(window.1)));
    let layout = open_page(&vm, &m);
    let bottom = f32::from(layout.page_y + layout.need);
    let lamp = Area {
        left: f32::from(MARGIN + m.dw) - LAMP_W,
        top: bottom - f32::from(FADER),
        right: f32::from(MARGIN + m.dw),
        bottom,
    };
    let shot = Shot::take("sound-sub", vm, window);
    assert!(
        !shot.find(lamp, near(theme.led_on)).is_empty(),
        "no lit sub lamp in {lamp:?}"
    );
}
