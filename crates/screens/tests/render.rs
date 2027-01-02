#![cfg(any(target_os = "macos", target_os = "linux"))]
#![expect(
    clippy::panic,
    reason = "the lint only excuses test functions, not their helpers"
)]

use std::sync::Arc;

use gpui::{
    AppContext as _, Bounds, Context, FocusHandle, HeadlessAppContext, Hsla, IntoElement, Pixels,
    PlatformTextSystem, Render, Rgba, Window, px, size,
};
use rstest::rstest;
use sone_kit::{
    fixtures::Fixture,
    layout::{
        FADER, LevelLayout, MARGIN, Metrics, Numeral, PageLayout, PageShape, TITLE_STRIP,
        TitleButtons, level_layout, page_layout, tiled_metrics, title_row,
    },
    theme::Theme,
    vm::{Channel, Current, Line, SourceTag, Vm},
};
use sone_screens::{Screen, bind_keys};
use sone_units::{Level, Volume};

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

#[derive(Clone, Copy, Debug, PartialEq)]
struct Area {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

impl Area {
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

#[cfg(target_os = "macos")]
fn text_system() -> Arc<dyn PlatformTextSystem> {
    Arc::new(gpui_platform_apple::AppleTextSystem::new())
}

#[cfg(target_os = "linux")]
fn text_system() -> Arc<dyn PlatformTextSystem> {
    gpui_platform::current_platform(true).text_system()
}

struct Shot {
    rgba: Vec<u8>,
    width: usize,
}

impl Shot {
    #[expect(
        clippy::expect_used,
        reason = "the lint only excuses test functions, not their helpers"
    )]
    fn take(name: &str, vm: Vm, (w, h): (f32, f32)) -> Self {
        let mut cx = HeadlessAppContext::with_platform(
            text_system(),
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
            .expect("the GPU draws the frame");
        if let Some(dir) = std::env::var_os("SONE_TEST_SHOTS") {
            let path = std::path::Path::new(&dir).join(format!("{name}-{w}x{h}.png"));
            image.save(path).expect("the shot directory is writable");
        }
        let width = usize::try_from(image.width()).expect("a frame is narrower than usize");
        Self {
            rgba: image.into_raw(),
            width,
        }
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "a pixel index is far below 2^24"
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

fn inked(paper: Hsla, ink: Hsla) -> impl Fn([f32; 3]) -> bool {
    let (paper, ink) = (luma(rgb(paper)), luma(rgb(ink)));
    let mid = f32::midpoint(paper, ink);
    move |px| {
        let spread = px.iter().copied().fold(f32::MIN, f32::max)
            - px.iter().copied().fold(f32::MAX, f32::min);
        spread < 40. && (luma(px) < mid) == (ink < paper)
    }
}

fn near(colour: Hsla) -> impl Fn([f32; 3]) -> bool {
    within(colour, 40.)
}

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

#[expect(
    clippy::expect_used,
    reason = "the lint only excuses test functions, not their helpers"
)]
const fn current(vm: &mut Vm) -> &mut Current {
    vm.current.as_mut().expect("the fixture has a current room")
}

fn main_with(edit: impl FnOnce(&mut Current)) -> Vm {
    let mut vm = Fixture::Main.vm();
    edit(current(&mut vm));
    vm
}

#[expect(
    clippy::expect_used,
    reason = "the lint only excuses test functions, not their helpers"
)]
fn full_readout(vm: &Vm, (w, h): (f32, f32)) -> (Numeral, Area) {
    let m = tiled_metrics(size(px(w), px(h)), vm.tray.len());
    let art = vm.current.as_ref().expect("a current room").art;
    let layout = level_layout(m.dw, m.display, art.into());
    let LevelLayout { numeral, line, .. } = layout;
    (numeral, Area::in_display(line))
}

#[expect(
    clippy::expect_used,
    reason = "the lint only excuses test functions, not their helpers"
)]
fn open_page(vm: &Vm, m: &Metrics) -> PageLayout {
    let current = vm.current.as_ref().expect("a current room");
    page_layout(m, PageShape::of(current, vm.page).expect("a page is open"))
}

fn digits_area(numeral: &Numeral) -> Area {
    const OVERFLOW: f32 = 12.;
    let mut area = Area::in_display(Bounds::new(
        gpui::point(numeral.right - numeral.width, numeral.top),
        size(numeral.width, numeral.size),
    ));
    area.left -= OVERFLOW;
    area.right += 2.;
    area
}

fn caption_area(numeral: &Numeral, line: Area) -> Area {
    let digits = digits_area(numeral);
    Area {
        top: digits.bottom - 2.,
        bottom: line.top - 1.,
        ..digits
    }
}

fn ends_in_an_ellipsis(ink: &[(f32, f32)]) -> bool {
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
    let mut vm = Fixture::Entry.vm();
    current(&mut vm).volume.entry = Some(digits.into());
    vm
}

#[rstest]
#[case::default_size((320., 540.))]
#[case::smallest((300., 480.))]
#[case::largest((380., 600.))]
fn caret_stands_on_the_digits_baseline(#[case] window: (f32, f32)) {
    let vm = Fixture::Entry.vm();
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

#[rstest]
#[case::typed_hundred(typed("100"), typed("3"), (320., 540.))]
#[case::typed_hundred_smallest(typed("100"), typed("3"), (300., 480.))]
#[case::typed_hundred_largest(typed("100"), typed("3"), (380., 600.))]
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

#[rstest]
#[case::smallest((300., 469.))]
#[case::standard((320., 540.))]
#[case::largest((380., 600.))]
fn grouped_volume_has_no_caption(#[case] window: (f32, f32)) {
    let vm = Fixture::Grouped.vm();
    let (numeral, line) = full_readout(&vm, window);
    let theme = Theme::dark();
    let shot = Shot::take("grouped-volume", vm, window);
    assert!(
        shot.ink(
            caption_area(&numeral, line),
            inked(theme.display, theme.ink_2)
        )
        .is_none()
    );
}

#[rstest]
#[case::set((320., 540.), None)]
#[case::set_smallest((300., 480.), None)]
#[case::set_largest((380., 600.), None)]
#[case::typed((320., 540.), Some("100"))]
#[case::typed_smallest((300., 480.), Some("100"))]
#[case::typed_largest((380., 600.), Some("100"))]
fn hundred_fits_the_two_digit_box(#[case] window: (f32, f32), #[case] entry: Option<&'static str>) {
    let reading = |value, entry: Option<&'static str>| {
        main_with(|room| {
            room.volume.value = Some(Volume::clamped(value));
            room.volume.entry = entry.map(Into::into);
        })
    };
    let theme = Theme::dark();
    let hundred = reading(100, entry);
    let (numeral, _) = full_readout(&hundred, window);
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

#[rstest]
#[case::tag_smallest(Some(SourceTag::Spotify), LONG_TITLE, (300., 480.))]
#[case::tag_wide_short(Some(SourceTag::AirPlay), LONG_TITLE, (380., 480.))]
#[case::tag_wide_tall(Some(SourceTag::Spotify), LONG_TITLE, (340., 600.))]
#[case::queue(None, LONG_TITLE, (340., 600.))]
#[case::queue_wide_short(None, LONG_TITLE, (380., 480.))]
#[case::queue_mid(None, LONG_TITLE, (360., 600.))]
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

#[rstest]
#[case::ever("Wide Wonderful Wanderings Ever")]
#[case::eve("Wide Wonderful Wanderings Eve")]
#[case::ev("Wide Wonderful Wanderings Ev")]
#[case::e("Wide Wonderful Wanderings E")]
fn a_fitting_title_keeps_the_rest_only_with_a_letter_of_it(#[case] title: &'static str) {
    const EDGE: f32 = 1.5;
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

#[rstest]
#[case::separate(Fixture::Main)]
#[case::joined(Fixture::Grouped)]
fn room_cards_catch_light_above_the_speakers(#[case] fixture: Fixture) {
    let vm = fixture.vm();
    let m = tiled_metrics(size(px(320.), px(540.)), vm.tray.len());
    let shot = Shot::take(&format!("cards-{fixture}"), vm, (320., 540.));
    // Sample clear of the grip, artwork, label and volume track.
    let top = f32::from(m.tray_y());
    let bottom = top + f32::from(m.tray);
    let theme = Theme::dark();
    for (x, middle) in [(16., theme.key_bot), (302., theme.key_top)] {
        let strip = |y| Area {
            left: x,
            top: y,
            right: x + 2.,
            bottom: y + 4.,
        };
        let light = |p| luma(p) > luma(rgb(middle));
        assert!(shot.ink(strip(top + 14.), light).is_some());
        assert!(shot.ink(strip(bottom - 18.), light).is_none());
    }
}

#[cfg(target_os = "macos")]
#[rstest]
#[case::narrow((300., 420.))]
#[case::normal((320., 470.))]
#[case::wide((380., 600.))]
fn room_title_stays_centered_when_sound_opens(#[case] window: (f32, f32)) {
    let row = Area::in_window(title_row(px(window.0), TitleButtons::SYSTEM).header);
    let title = |fixture: Fixture| {
        let shot = Shot::take(&format!("title-{fixture}"), fixture.vm(), window);
        shot.ink(row, solid(Theme::dark().ink)).unwrap()
    };
    let volume = title(Fixture::Tv);
    let sound = title(Fixture::Sound);
    assert_eq!(volume, sound);
    assert!((f32::midpoint(sound.left, sound.right) - window.0 / 2.).abs() <= 1.);
    assert!(sound.right - sound.left >= 78.);
}

#[cfg(target_os = "macos")]
#[rstest]
#[case::smallest((300., 420.))]
#[case::default_size((320., 470.))]
fn kitchen_in_the_group_title_ends_in_a_letter(#[case] window: (f32, f32)) {
    let row = Area::in_window(title_row(px(window.0), TitleButtons::SYSTEM).header);
    let shot = Shot::take("group-title", Fixture::Grouped.vm(), window);
    let members = shot.find(row, solid(Theme::dark().ink_2));
    let tail = bounds_of(&members).unwrap();
    // The final n has ink well above the baseline. An ellipsis only has dots.
    assert!(
        members
            .iter()
            .any(|&(x, y)| x >= tail.right - 4. && y < tail.bottom - 4.)
    );
}

#[rstest]
#[case::smallest((300., 480.))]
#[case::default_size((320., 540.))]
fn header_name_keeps_the_members(#[case] window: (f32, f32)) {
    let mut vm = Fixture::Grouped.vm();
    current(&mut vm).name = LONG_NAME.into();
    let name_row = Area::in_window(title_row(px(window.0), TitleButtons::SYSTEM).header);
    let shot = Shot::take("header-name", vm, window);
    name_then_members(&shot, name_row, 7.5);
}

#[rstest]
#[case::smallest((300., 469.))]
#[case::largest((380., 600.))]
fn room_title_stays_the_same_with_night_mode_or_polling(#[case] window: (f32, f32)) {
    let row = Area::in_window(title_row(px(window.0), TitleButtons::SYSTEM).header);
    let theme = Theme::dark();
    let title = |fixture: Fixture| {
        Shot::take(&format!("header-{fixture}"), fixture.vm(), window)
            .ink(row, inked(theme.display, theme.ink_2))
            .unwrap()
    };
    let plain = title(Fixture::Main);
    assert_eq!(title(Fixture::Tv), plain);
    assert_eq!(title(Fixture::Polling), plain);
}

fn name_then_members(shot: &Shot, row: Area, space: f32) {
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

fn widest_gap(ink: &[(f32, f32)]) -> f32 {
    let mut columns: Vec<f32> = ink.iter().map(|(x, _)| *x).collect();
    columns.sort_by(f32::total_cmp);
    columns
        .windows(2)
        .map(|pair| pair[1] - pair[0] - 1. / SCALE)
        .fold(0., f32::max)
}

#[rstest]
#[case::default_size((320., 540.))]
#[case::smallest((300., 480.))]
#[case::largest((380., 600.))]
fn sub_row_shows_on_a_home_theatre_sound_page(#[case] window: (f32, f32)) {
    const LAMP_W: f32 = 44.;
    let theme = Theme::dark();
    let mut vm = Fixture::Sound.vm();
    current(&mut vm).sound.sub = Some(Channel {
        on: true,
        level: Level::clamped(-3),
    });
    let m = tiled_metrics(size(px(window.0), px(window.1)), vm.tray.len());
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
