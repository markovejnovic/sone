//! Keys: every variant of design.md section 5.3, with its press, hold, LED, legend and tooltip.
//!
//! A [`Key`] is told what it is ([`Kind`]), what it says (an icon, a legend, or children of the
//! caller's) and what it does; it decides every colour from the [`Theme`]. The
//! caller positions and sizes it with [`Styled`] methods.
//!
//! Behaviour:
//! - mouse-down draws the pressed state at once; release eases back over 90 ms;
//! - [`Key::on_press`] fires on mouse-up inside the key, so dragging off cancels a press, and
//!   on Return or Space while the key has keyboard focus;
//! - [`Key::on_hold`] (`-` and `+`) fires on mouse-down and repeats while held (400 ms, then
//!   every 80 ms, two per step after 1.5 s; ⇧ steps 5); Return fires it once;
//! - a key with neither handler, a disabled key, a plate and a ghost are inert: no hover, no
//!   press, no focus, the default cursor;
//! - keyboard focus reaches a key only by Tab, never by a click, and shows a `focus` ring.
//!
//! The press lives in keyed state under the key's id, so ids must be unique within the window.

use std::{
    fmt,
    rc::Rc,
    time::{Duration, Instant},
};

use dial_kit::theme::Theme;
use gpui::{
    AnyElement, App, Background, BoxShadow, ClickEvent, Div, ElementId, Entity, Hsla,
    InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, MouseUpEvent, ParentElement,
    Pixels, RenderOnce, SharedString, StatefulInteractiveElement as _, StyleRefinement, Styled,
    Task, Window, div, linear_color_stop, linear_gradient, prelude::FluentBuilder as _, px,
};

use crate::{
    flash::flash_lit,
    gesture::{hold_step, repeat_at},
    icon::{Icon, icon},
    legend::{Caps, caps},
    motion::{self, child_id},
    shadow::{glow, inner, outer, ring},
    tooltip::Tooltip,
};

/// How long a released key takes to rise.
const RELEASE: Duration = Duration::from_millis(90);

/// What a key is (design.md section 5.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// Transport keys, `-` `+`, rooms that are not selected.
    Raised,
    /// A two-state key (`MUTE`, page latches, lamp keys); on is drawn pressed in.
    Latch { on: bool },
    /// The selected room: raised, with a `sel` ring.
    Selected,
    /// Play, pause, stop and `SEARCH AGAIN`.
    Accent,
    /// A flat glyph on the display (the equalizer); `open` while its page shows, drawn held down.
    Glyph { open: bool },
    /// An inert label in a key's place (`TV AUDIO`).
    Plate,
    /// An empty outline standing in for a room while discovering.
    Ghost,
}

impl Kind {
    /// The colour of this kind's legend and icons; `primary` keeps an unlatched legend `ink`
    /// (`MUTE`).
    #[must_use]
    pub const fn ink(self, disabled: bool, primary: bool, theme: &Theme) -> Hsla {
        if disabled {
            return theme.ink_3;
        }
        match self {
            Self::Raised
            | Self::Selected
            | Self::Latch { on: true }
            | Self::Glyph { open: true } => theme.ink,
            Self::Latch { on: false } if primary => theme.ink,
            Self::Latch { on: false } | Self::Plate | Self::Glyph { open: false } => theme.ink_2,
            Self::Accent => theme.acc_ink,
            Self::Ghost => theme.ink_3,
        }
    }

    /// The corner radius: 7 for a glyph, 12 for the rest.
    #[must_use]
    pub const fn radius(self) -> Pixels {
        match self {
            Self::Glyph { .. } => px(7.),
            Self::Raised
            | Self::Latch { .. }
            | Self::Selected
            | Self::Accent
            | Self::Plate
            | Self::Ghost => px(12.),
        }
    }

    const fn takes_input(self) -> bool {
        match self {
            Self::Raised
            | Self::Latch { .. }
            | Self::Selected
            | Self::Accent
            | Self::Glyph { .. } => true,
            Self::Plate | Self::Ghost => false,
        }
    }

    const fn hovers(self) -> bool {
        match self {
            Self::Raised
            | Self::Latch { on: false }
            | Self::Selected
            | Self::Glyph { open: false } => true,
            Self::Latch { on: true }
            | Self::Accent
            | Self::Glyph { open: true }
            | Self::Plate
            | Self::Ghost => false,
        }
    }
}

/// A look the key is drawn in whatever the pointer does, for galleries and tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pose {
    Hover,
    Pressed,
    /// The keyboard focus ring.
    Focused,
}

type OnPress = Rc<dyn Fn(&mut Window, &mut App)>;
type OnHold = Rc<dyn Fn(i16, &mut Window, &mut App)>;

/// A key; see the module docs.
#[derive(IntoElement)]
pub struct Key {
    id: ElementId,
    kind: Kind,
    base: Div,
    disabled: bool,
    primary: bool,
    flash: Option<Instant>,
    icon: Option<Icon>,
    icon_size: Option<Pixels>,
    legend: Option<SharedString>,
    stacked: bool,
    tooltip: Option<SharedString>,
    on_press: Option<OnPress>,
    on_hold: Option<OnHold>,
    pose: Option<Pose>,
}

impl Key {
    #[must_use]
    pub fn new(id: impl Into<ElementId>, kind: Kind) -> Self {
        Self {
            id: id.into(),
            kind,
            base: div().flex().items_center().justify_center(),
            disabled: false,
            primary: false,
            flash: None,
            icon: None,
            icon_size: None,
            legend: None,
            stacked: false,
            tooltip: None,
            on_press: None,
            on_hold: None,
            pose: None,
        }
    }

    /// Greys the key out: `ink-3` legend, icons at 55 %, LED at half strength, no input. An
    /// accent key turns raised.
    #[must_use]
    pub const fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Keeps an unlatched latch key's legend in `ink`, as on the primary `MUTE` key.
    #[must_use]
    pub const fn primary(mut self) -> Self {
        self.primary = true;
        self
    }

    /// Flashes the icon vermilion twice from `since` (a failed write), if given.
    #[must_use]
    pub const fn flash(mut self, since: Option<Instant>) -> Self {
        self.flash = since;
        self
    }

    /// The icon: 22 pt alone (26 on an accent key), 18 beside a legend, 20 over one.
    #[must_use]
    pub const fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Overrides the icon's size (16 for the TV plate, 18 on a lamp key).
    #[must_use]
    pub const fn icon_size(mut self, size: Pixels) -> Self {
        self.icon_size = Some(size);
        self
    }

    /// The legend, in capitals, set by length ([`Caps::key_for`]).
    #[must_use]
    pub fn legend(mut self, text: impl Into<SharedString>) -> Self {
        self.legend = Some(text.into());
        self
    }

    /// Puts the icon over the legend (latch keys) instead of beside it.
    #[must_use]
    pub const fn stacked(mut self) -> Self {
        self.stacked = true;
        self
    }

    /// The tooltip: the action and its shortcut, sentence case (`Mute (M)`).
    #[must_use]
    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.tooltip = Some(text.into());
        self
    }

    /// Runs `action` on mouse-up inside the key, or on Return.
    #[must_use]
    pub fn on_press(mut self, action: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Rc::new(action));
        self
    }

    /// Runs `step` with 1 (⇧: 5) on mouse-down, then repeats it while the key is held: after
    /// 400 ms, every 80 ms, with 2 after 1.5 s. Return runs it once with 1.
    #[must_use]
    pub fn on_hold(mut self, step: impl Fn(i16, &mut Window, &mut App) + 'static) -> Self {
        self.on_hold = Some(Rc::new(step));
        self
    }

    /// Draws the key in `pose` whatever the pointer does.
    #[must_use]
    pub const fn pose(mut self, pose: Pose) -> Self {
        self.pose = Some(pose);
        self
    }

    const fn takes_input(&self) -> bool {
        !self.disabled
            && self.kind.takes_input()
            && (self.on_press.is_some() || self.on_hold.is_some())
    }
}

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Key")
            .field("id", &self.id)
            .field("kind", &self.kind)
            .field("disabled", &self.disabled)
            .field("icon", &self.icon)
            .field("legend", &self.legend)
            .finish_non_exhaustive()
    }
}

impl Styled for Key {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl ParentElement for Key {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.base.extend(elements);
    }
}

/// A key's mouse press, kept between frames.
#[derive(Default)]
struct Press {
    down: bool,
    released: Option<Instant>,
    /// The hold repeat; dropping it stops the repeat.
    repeat: Option<Task<()>>,
}

impl RenderOnce for Key {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let live = self.takes_input();
        let press = live.then(|| {
            window.use_keyed_state(child_id(&self.id, "press"), cx, |_, _| Press::default())
        });
        let depth = match self.pose {
            Some(Pose::Pressed) => 1.,
            Some(Pose::Hover | Pose::Focused) => 0.,
            None => press.as_ref().map_or(0., |press| depth(press, window, cx)),
        };
        let face = Face::of(
            self.kind,
            self.disabled,
            self.pose == Some(Pose::Hover),
            &theme,
        )
        .mix(&Face::pressed(self.kind, self.disabled, &theme), depth);
        let ink = self.kind.ink(self.disabled, self.primary, &theme);
        // An engaged latch's icon is lit vermilion in place of an LED; a failed write blinks it.
        let flashing = self
            .flash
            .map(|since| flash_lit(since, &self.id, window, cx));
        let icon_ink = match (flashing, self.kind) {
            (Some(true), _) => theme.led_on,
            (None, Kind::Latch { on: true }) if !self.disabled => theme.led_on,
            (Some(false) | None, _) => ink,
        };
        let label = self.label(ink, icon_ink);
        let focus_ring = focus_shadows(&face.shadows, &theme);
        let hover = (live && depth == 0. && self.kind.hovers() && self.pose.is_none())
            .then(|| Face::of(self.kind, self.disabled, true, &theme).fill);
        let shadows = if self.pose == Some(Pose::Focused) {
            focus_ring.clone()
        } else {
            face.shadows.clone()
        };
        let element = self
            .base
            .id(self.id.clone())
            .flex_none()
            .rounded(self.kind.radius())
            .bg(face.fill)
            .shadow(shadows)
            .children(label)
            .when_some(self.tooltip, |key, text| key.tooltip(Tooltip::text(text)));
        let Some(press) = press else {
            return element;
        };
        element
            .tab_index(0)
            .cursor_pointer()
            .focus_visible(move |style| style.shadow(focus_ring))
            .when_some(hover, |key, fill| key.hover(move |style| style.bg(fill)))
            .on_mouse_down(MouseButton::Left, {
                let press = press.clone();
                let on_hold = self.on_hold.clone();
                move |event: &MouseDownEvent, window, cx| {
                    // Focus moves by Tab only: a clicked key would otherwise show the focus ring
                    // as soon as the next arrow key goes to the volume.
                    window.prevent_default();
                    let repeat = on_hold.as_ref().map(|step| {
                        step(hold_step(Duration::ZERO, event.modifiers.shift), window, cx);
                        hold(step.clone(), event.modifiers.shift, window, cx)
                    });
                    press.update(cx, |press, cx| {
                        press.down = true;
                        press.released = None;
                        press.repeat = repeat;
                        cx.notify();
                    });
                }
            })
            .on_mouse_up(MouseButton::Left, release(&press))
            .on_mouse_up_out(MouseButton::Left, release(&press))
            .on_click({
                let (on_press, on_hold) = (self.on_press, self.on_hold);
                move |event: &ClickEvent, window, cx| match (&on_press, &on_hold) {
                    (Some(action), _) => action(window, cx),
                    (None, Some(step)) if matches!(event, ClickEvent::Keyboard(_)) => {
                        step(1, window, cx);
                    }
                    (None, _) => {}
                }
            })
    }
}

impl Key {
    /// The icon in `icon_ink` and the legend in `ink`, laid out as asked.
    fn label(&self, ink: Hsla, icon_ink: Hsla) -> Option<Div> {
        let icon_ink = if self.disabled {
            icon_ink.opacity(0.55)
        } else {
            icon_ink
        };
        let legend = self.legend.as_ref().map(|text| {
            div()
                .flex()
                .flex_col()
                .items_center()
                .child(caps(Caps::key_for(text), text, ink))
        });
        let alone = legend.is_none();
        let glyph = self.icon.map(|which| {
            let size = self
                .icon_size
                .unwrap_or_else(|| match (alone, self.stacked) {
                    (true, _) if self.kind == Kind::Accent && !self.disabled => px(26.),
                    (true, _) => px(22.),
                    (false, true) => px(20.),
                    (false, false) => px(18.),
                });
            icon(which, size, icon_ink)
        });
        match (glyph, legend) {
            (None, None) => None,
            (Some(glyph), None) => Some(div().flex().child(glyph)),
            (None, Some(legend)) => Some(legend),
            (Some(glyph), Some(legend)) => {
                let row = div().flex().items_center().child(glyph).child(legend);
                Some(if self.stacked {
                    row.flex_col().gap(px(5.))
                } else {
                    row.flex_row().gap(px(7.))
                })
            }
        }
    }
}

/// How far in the key is drawn, 0 (up) to 1 (pressed); asks for frames while it rises.
fn depth(press: &Entity<Press>, window: &Window, cx: &App) -> f32 {
    let press = press.read(cx);
    if press.down {
        return 1.;
    }
    let Some(released) = press.released else {
        return 0.;
    };
    if cx.reduce_motion() {
        return 0.;
    }
    let t = motion::now(cx)
        .saturating_duration_since(released)
        .as_secs_f32()
        / RELEASE.as_secs_f32();
    if t >= 1. {
        return 0.;
    }
    window.request_animation_frame();
    1. - motion::ease_out(t)
}

/// Releases the key wherever the button comes up, stopping any hold repeat.
fn release(press: &Entity<Press>) -> impl Fn(&MouseUpEvent, &mut Window, &mut App) + 'static {
    let press = press.clone();
    move |_, _, cx| {
        press.update(cx, |press, cx| {
            if !press.down {
                return;
            }
            press.down = false;
            press.released = Some(motion::now(cx));
            press.repeat = None;
            cx.notify();
        });
    }
}

/// Repeats `step` while the key stays down; the task stops when dropped.
///
/// Time comes from the executor's clock, which is the system clock in the app and the test
/// clock in tests.
fn hold(step: OnHold, big: bool, window: &Window, cx: &App) -> Task<()> {
    let clock = cx.background_executor().clone();
    let pressed = clock.now();
    window.spawn(cx, async move |cx| {
        let mut n = 0u32;
        loop {
            let wait = (pressed + repeat_at(n)).saturating_duration_since(clock.now());
            clock.timer(wait).await;
            let amount = hold_step(clock.now().saturating_duration_since(pressed), big);
            if cx.update(|window, cx| step(amount, window, cx)).is_err() {
                return;
            }
            n = n.saturating_add(1);
        }
    })
}

/// A key's fill and shadows for one look.
#[derive(Clone, Debug, PartialEq)]
struct Face {
    fill: Background,
    top: Hsla,
    bot: Hsla,
    shadows: Vec<BoxShadow>,
}

impl Face {
    /// The look at rest; `hover` lightens the keys that hover.
    fn of(kind: Kind, disabled: bool, hover: bool, theme: &Theme) -> Self {
        let raised = |top, bot, edge: BoxShadow| {
            Self::new(
                top,
                bot,
                vec![
                    edge,
                    inner(0., 1., 0., theme.key_hi),
                    outer(0., 1., 1., theme.key_shadow_1),
                    outer(0., 2., 5., theme.key_shadow_2),
                ],
            )
        };
        let edge = ring(0.5, theme.key_edge);
        let (top, bot) = if hover && kind.hovers() {
            (theme.key_hover_top, theme.key_hover_bot)
        } else {
            (theme.key_top, theme.key_bot)
        };
        match kind {
            Kind::Accent if disabled => raised(top, bot, edge),
            Kind::Accent => Self::new(
                theme.acc_top,
                theme.acc_bot,
                vec![
                    ring(0.5, theme.acc_edge),
                    inner(0., 1., 0., theme.acc_hi),
                    outer(0., 1., 1., theme.key_shadow_1),
                    outer(0., 2., 5., theme.key_shadow_2),
                ],
            ),
            Kind::Raised | Kind::Latch { on: false } => raised(top, bot, edge),
            Kind::Selected => raised(top, bot, ring(1.5, theme.sel)),
            Kind::Latch { on: true } | Kind::Glyph { open: true } => {
                Self::pressed(kind, disabled, theme)
            }
            Kind::Glyph { open: false } if hover && !disabled => {
                Self::flat(theme.glyph_hover, Vec::new())
            }
            Kind::Glyph { open: false } => Self::flat(gpui::transparent_black(), Vec::new()),
            Kind::Plate => Self::flat(theme.plate, vec![ring(1., theme.ink_4)]),
            Kind::Ghost => Self::flat(gpui::transparent_black(), vec![ring(1., theme.ink_4)]),
        }
    }

    /// The look while the mouse holds the key down (and of a latched or open key).
    fn pressed(kind: Kind, disabled: bool, theme: &Theme) -> Self {
        let sunk = |top, bot, edge| {
            Self::new(
                top,
                bot,
                vec![
                    edge,
                    inner(0., 1.5, 3., theme.key_shadow_1),
                    outer(0., 1., 0., theme.key_hi),
                ],
            )
        };
        let edge = ring(0.5, theme.key_edge);
        match kind {
            Kind::Accent if disabled => sunk(theme.key_down_top, theme.key_down_bot, edge),
            Kind::Accent => Self::new(
                theme.acc_bot,
                theme.acc_bot,
                vec![
                    inner(0., 1.5, 3., theme.acc_down_shadow),
                    outer(0., 1., 0., theme.key_hi),
                ],
            ),
            Kind::Raised | Kind::Latch { .. } => sunk(theme.key_down_top, theme.key_down_bot, edge),
            Kind::Selected => sunk(theme.key_down_top, theme.key_down_bot, ring(1.5, theme.sel)),
            Kind::Glyph { .. } => Self::flat(
                theme.glyph_down,
                vec![inner(0., 1., 2., theme.display_inset_1)],
            ),
            Kind::Plate | Kind::Ghost => Self::of(kind, disabled, false, theme),
        }
    }

    fn new(top: Hsla, bot: Hsla, shadows: Vec<BoxShadow>) -> Self {
        Self {
            fill: gradient(top, bot),
            top,
            bot,
            shadows,
        }
    }

    fn flat(fill: Hsla, shadows: Vec<BoxShadow>) -> Self {
        Self {
            fill: fill.into(),
            top: fill,
            bot: fill,
            shadows,
        }
    }

    /// This look moved `t` of the way to `other`: colours blend, shadows cross-fade.
    fn mix(self, other: &Self, t: f32) -> Self {
        if t <= 0. {
            return self;
        }
        if t >= 1. {
            return other.clone();
        }
        let top = blend(self.top, other.top, t);
        let bot = blend(self.bot, other.bot, t);
        let fade = |shadows: &[BoxShadow], by: f32| {
            shadows
                .iter()
                .map(move |shadow| BoxShadow {
                    color: shadow.color.opacity(by),
                    ..shadow.clone()
                })
                .collect::<Vec<_>>()
        };
        let mut shadows = fade(&self.shadows, 1. - t);
        shadows.extend(fade(&other.shadows, t));
        Self {
            fill: gradient(top, bot),
            top,
            bot,
            shadows,
        }
    }
}

/// The shadows plus the keyboard focus ring outside the key.
fn focus_shadows(shadows: &[BoxShadow], theme: &Theme) -> Vec<BoxShadow> {
    let mut with_ring = shadows.to_vec();
    with_ring.push(glow(0., 2., theme.focus));
    with_ring
}

/// A 180° two-stop gradient, `top` to `bot`.
#[must_use]
pub fn gradient(top: Hsla, bot: Hsla) -> Background {
    linear_gradient(180., linear_color_stop(top, 0.), linear_color_stop(bot, 1.))
}

/// `a` moved `t` of the way to `b`, in RGB.
fn blend(a: Hsla, b: Hsla, t: f32) -> Hsla {
    let (a, b) = (a.to_rgb(), b.to_rgb());
    gpui::Rgba {
        r: motion::mix(a.r, b.r, t),
        g: motion::mix(a.g, b.g, t),
        b: motion::mix(a.b, b.b, t),
        a: motion::mix(a.a, b.a, t),
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case::raised(Kind::Raised, false, false, Theme::dark().ink)]
    #[case::latch_off(Kind::Latch { on: false }, false, false, Theme::dark().ink_2)]
    #[case::mute_off(Kind::Latch { on: false }, false, true, Theme::dark().ink)]
    #[case::latch_on(Kind::Latch { on: true }, false, false, Theme::dark().ink)]
    #[case::accent(Kind::Accent, false, false, Theme::dark().acc_ink)]
    #[case::glyph(Kind::Glyph { open: false }, false, false, Theme::dark().ink_2)]
    #[case::glyph_open(Kind::Glyph { open: true }, false, false, Theme::dark().ink)]
    #[case::plate(Kind::Plate, false, false, Theme::dark().ink_2)]
    #[case::disabled_accent(Kind::Accent, true, false, Theme::dark().ink_3)]
    fn legend_ink_follows_the_key_table(
        #[case] kind: Kind,
        #[case] disabled: bool,
        #[case] primary: bool,
        #[case] expected: Hsla,
    ) {
        assert_eq!(kind.ink(disabled, primary, &Theme::dark()), expected);
    }

    /// A disabled accent key loses its vermilion and looks raised.
    #[test]
    fn disabled_accent_turns_raised() {
        let theme = Theme::dark();
        let disabled = Face::of(Kind::Accent, true, false, &theme);
        assert_eq!(disabled, Face::of(Kind::Raised, false, false, &theme));
    }

    /// A latched key rests in the pressed look.
    #[test]
    fn latched_rests_pressed() {
        let theme = Theme::dark();
        assert_eq!(
            Face::of(Kind::Latch { on: true }, false, false, &theme),
            Face::pressed(Kind::Latch { on: true }, false, &theme)
        );
    }

    #[rstest]
    #[case::up(0.)]
    #[case::down(1.)]
    fn mix_ends_on_either_look(#[case] t: f32) {
        let theme = Theme::dark();
        let up = Face::of(Kind::Raised, false, false, &theme);
        let down = Face::pressed(Kind::Raised, false, &theme);
        let expected = if t == 0. { up.clone() } else { down.clone() };
        assert_eq!(up.mix(&down, t), expected);
    }
}
