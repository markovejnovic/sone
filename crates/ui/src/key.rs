use std::{
    rc::Rc,
    time::{Duration, Instant},
};

use gpui::{
    AnyElement, App, Background, BoxShadow, Div, ElementId, Entity, Hsla, InteractiveElement as _,
    IntoElement, MouseButton, MouseUpEvent, ParentElement, Pixels, RenderOnce, SharedString,
    StatefulInteractiveElement as _, StyleRefinement, Styled, Window, div, linear_color_stop,
    linear_gradient, prelude::FluentBuilder as _, px,
};
use sone_kit::theme::Theme;

use crate::{
    flash::flash_lit,
    icon::{Icon, icon},
    legend::{Caps, caps},
    motion::{self, child_id},
    shadow::{glow, inner, outer, ring},
    tooltip::Tooltip,
};

const RELEASE: Duration = Duration::from_millis(90);
/// Between a glyph and the legend beside it.
pub const LEGEND_GAP: Pixels = px(7.);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Raised,
    /// A key that stands back from the raised ones: only its icon until pointed at.
    Quiet,
    /// A key over a face someone else draws.
    Bare,
    Latch {
        on: bool,
    },
    Selected,
    Accent,
    Glyph {
        open: bool,
    },
    Plate,
    Ghost,
}

impl Kind {
    #[must_use]
    pub const fn radius(self) -> Pixels {
        match self {
            Self::Glyph { .. } => px(7.),
            Self::Raised
            | Self::Quiet
            | Self::Latch { .. }
            | Self::Selected
            | Self::Accent
            | Self::Bare
            | Self::Plate
            | Self::Ghost => px(12.),
        }
    }

    const fn takes_input(self) -> bool {
        match self {
            Self::Raised
            | Self::Quiet
            | Self::Latch { .. }
            | Self::Selected
            | Self::Accent
            | Self::Bare
            | Self::Glyph { .. } => true,
            Self::Plate | Self::Ghost => false,
        }
    }

    const fn hovers(self) -> bool {
        match self {
            Self::Raised
            | Self::Quiet
            | Self::Latch { on: false }
            | Self::Selected
            | Self::Glyph { open: false } => true,
            Self::Latch { on: true }
            | Self::Accent
            | Self::Bare
            | Self::Glyph { open: true }
            | Self::Plate
            | Self::Ghost => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pose {
    Hover,
    Pressed,
    Focused,
}

type OnPress = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(derive_more::Debug, IntoElement)]
pub struct Key {
    id: ElementId,
    kind: Kind,
    #[debug(skip)]
    base: Div,
    disabled: bool,
    flash: Option<Instant>,
    icon: Option<Icon>,
    icon_size: Option<Pixels>,
    legend: Option<SharedString>,
    stacked: bool,
    tooltip: Option<SharedString>,
    #[debug(skip)]
    on_press: Option<OnPress>,
    #[debug(skip)]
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
            flash: None,
            icon: None,
            icon_size: None,
            legend: None,
            stacked: false,
            tooltip: None,
            on_press: None,
            pose: None,
        }
    }

    #[must_use]
    pub const fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    #[must_use]
    pub const fn flash(mut self, since: Option<Instant>) -> Self {
        self.flash = since;
        self
    }

    #[must_use]
    pub const fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    #[must_use]
    pub const fn icon_size(mut self, size: Pixels) -> Self {
        self.icon_size = Some(size);
        self
    }

    #[must_use]
    pub fn legend(mut self, text: impl Into<SharedString>) -> Self {
        self.legend = Some(text.into());
        self
    }

    #[must_use]
    pub const fn stacked(mut self) -> Self {
        self.stacked = true;
        self
    }

    #[must_use]
    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.tooltip = Some(text.into());
        self
    }

    #[must_use]
    pub fn on_press(mut self, action: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Rc::new(action));
        self
    }

    #[must_use]
    pub const fn pose(mut self, pose: Pose) -> Self {
        self.pose = Some(pose);
        self
    }

    const fn takes_input(&self) -> bool {
        !self.disabled && self.kind.takes_input() && self.on_press.is_some()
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

#[derive(Default)]
struct Press {
    down: bool,
    released: Option<Instant>,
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
        let look = Look {
            kind: self.kind,
            disabled: self.disabled,
        };
        let face = if self.pose == Some(Pose::Hover) {
            look.hovered(&theme)
        } else {
            look.resting(&theme).mix(&look.pressed(&theme), depth)
        };
        let ink = look.ink(&theme);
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
            .then(|| look.hovered(&theme).fill);
        let shadows = if self.pose == Some(Pose::Focused) {
            focus_ring.clone()
        } else {
            face.shadows.clone()
        };
        let mut element = self
            .base
            .id(self.id.clone())
            .flex_none()
            .rounded(self.kind.radius())
            .when_some(self.tooltip, |key, text| {
                #[cfg(target_os = "ios")]
                let key = key.role(gpui::Role::Button).aria_label(text.clone());
                key.tooltip(Tooltip::text(text))
            });
        // Icon buttons keep a compact highlight. Custom rows use the full key face.
        let compact = cfg!(target_vendor = "apple") && matches!(self.kind, Kind::Glyph { .. });
        if compact && let Some(label) = label {
            let glyph = label
                .flex_none()
                .p(px(3.))
                .rounded(px(6.))
                .bg(face.fill)
                .shadow(shadows)
                .when_some(hover, |glyph, fill| {
                    glyph.group_hover("glyph-key", |style| style.bg(fill))
                });
            element = element.group("glyph-key").child(glyph);
        } else {
            element = element
                .bg(face.fill)
                .shadow(shadows)
                .children(label)
                .when_some(hover, |key, fill| key.hover(move |style| style.bg(fill)));
        }
        let Some(press) = press else {
            return element;
        };
        element
            .tab_index(0)
            .cursor_pointer()
            .focus_visible(move |style| style.shadow(focus_ring))
            .on_mouse_down(MouseButton::Left, {
                let press = press.clone();
                move |_, window, cx| {
                    window.prevent_default();
                    press.update(cx, |press, cx| {
                        press.down = true;
                        press.released = None;
                        cx.notify();
                    });
                }
            })
            .on_mouse_up(MouseButton::Left, release(&press))
            .on_mouse_up_out(MouseButton::Left, release(&press))
            .when_some(self.on_press, |key, press| {
                key.on_click(move |_, window, cx| press(window, cx))
            })
    }
}

impl Key {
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
                    row.flex_row().gap(LEGEND_GAP)
                })
            }
        }
    }
}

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

fn release(press: &Entity<Press>) -> impl Fn(&MouseUpEvent, &mut Window, &mut App) + 'static {
    let press = press.clone();
    move |_, _, cx| {
        press.update(cx, |press, cx| {
            if !press.down {
                return;
            }
            press.down = false;
            press.released = Some(motion::now(cx));
            cx.notify();
        });
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Face {
    fill: Background,
    top: Hsla,
    bot: Hsla,
    shadows: Vec<BoxShadow>,
}

/// A key's drawing, before anyone touches it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Look {
    kind: Kind,
    disabled: bool,
}

impl Look {
    const fn ink(self, theme: &Theme) -> Hsla {
        if self.disabled {
            return theme.ink_3;
        }
        match self.kind {
            Kind::Raised
            | Kind::Quiet
            | Kind::Bare
            | Kind::Selected
            | Kind::Latch { on: true }
            | Kind::Glyph { open: true } => theme.ink,
            Kind::Latch { on: false } | Kind::Plate | Kind::Glyph { open: false } => theme.ink_2,
            Kind::Accent => theme.acc_ink,
            Kind::Ghost => theme.ink_3,
        }
    }

    fn resting(self, theme: &Theme) -> Face {
        self.lifted(theme.key_top, theme.key_bot, theme)
    }

    fn hovered(self, theme: &Theme) -> Face {
        match self.kind {
            Kind::Glyph { open: false } | Kind::Quiet if !self.disabled => {
                Face::flat(theme.glyph_hover, Vec::new())
            }
            Kind::Raised | Kind::Latch { on: false } | Kind::Selected => {
                self.lifted(theme.key_hover_top, theme.key_hover_bot, theme)
            }
            Kind::Quiet
            | Kind::Bare
            | Kind::Glyph { .. }
            | Kind::Latch { on: true }
            | Kind::Accent
            | Kind::Plate
            | Kind::Ghost => self.resting(theme),
        }
    }

    fn lifted(self, top: Hsla, bot: Hsla, theme: &Theme) -> Face {
        let raised = |top, bot, edge: BoxShadow, light: Hsla| {
            Face::new(
                top,
                bot,
                vec![
                    edge,
                    inner(0., 1., 0., light),
                    outer(0., 1., 1., theme.key_shadow_1),
                    outer(0., 2., 5., theme.key_shadow_2),
                ],
            )
        };
        match self.kind {
            Kind::Accent if !self.disabled => raised(
                theme.acc_top,
                theme.acc_bot,
                ring(0.5, theme.acc_edge),
                theme.acc_hi,
            ),
            Kind::Accent | Kind::Raised | Kind::Latch { on: false } => {
                raised(top, bot, ring(0.5, theme.key_edge), theme.key_hi)
            }
            Kind::Selected => raised(top, bot, ring(1.5, theme.sel), theme.key_hi),
            Kind::Latch { on: true } | Kind::Glyph { open: true } => self.pressed(theme),
            Kind::Glyph { open: false } | Kind::Quiet | Kind::Bare => {
                Face::flat(gpui::transparent_black(), Vec::new())
            }
            Kind::Plate => Face::flat(theme.plate, vec![ring(1., theme.ink_4)]),
            Kind::Ghost => Face::flat(gpui::transparent_black(), vec![ring(1., theme.ink_4)]),
        }
    }

    fn pressed(self, theme: &Theme) -> Face {
        let sunk = |edge| {
            Face::new(
                theme.key_down_top,
                theme.key_down_bot,
                vec![
                    edge,
                    inner(0., 1.5, 3., theme.key_shadow_1),
                    outer(0., 1., 0., theme.key_hi),
                ],
            )
        };
        match self.kind {
            Kind::Accent if !self.disabled => Face::new(
                theme.acc_bot,
                theme.acc_bot,
                vec![
                    inner(0., 1.5, 3., theme.acc_down_shadow),
                    outer(0., 1., 0., theme.key_hi),
                ],
            ),
            Kind::Accent | Kind::Raised | Kind::Latch { .. } => sunk(ring(0.5, theme.key_edge)),
            Kind::Selected => sunk(ring(1.5, theme.sel)),
            Kind::Glyph { .. } | Kind::Quiet => Face::flat(
                theme.glyph_down,
                vec![inner(0., 1., 2., theme.display_inset_1)],
            ),
            Kind::Bare | Kind::Plate | Kind::Ghost => self.resting(theme),
        }
    }
}

impl Face {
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

fn focus_shadows(shadows: &[BoxShadow], theme: &Theme) -> Vec<BoxShadow> {
    let mut with_ring = shadows.to_vec();
    with_ring.push(glow(0., 2., theme.focus));
    with_ring
}

#[must_use]
pub fn gradient(top: Hsla, bot: Hsla) -> Background {
    linear_gradient(180., linear_color_stop(top, 0.), linear_color_stop(bot, 1.))
}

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

    const fn live(kind: Kind) -> Look {
        Look {
            kind,
            disabled: false,
        }
    }

    const DISABLED_ACCENT: Look = Look {
        kind: Kind::Accent,
        disabled: true,
    };

    #[rstest]
    #[case::raised(live(Kind::Raised), Theme::dark().ink)]
    #[case::latch_off(live(Kind::Latch { on: false }), Theme::dark().ink_2)]
    #[case::latch_on(live(Kind::Latch { on: true }), Theme::dark().ink)]
    #[case::accent(live(Kind::Accent), Theme::dark().acc_ink)]
    #[case::glyph(live(Kind::Glyph { open: false }), Theme::dark().ink_2)]
    #[case::glyph_open(live(Kind::Glyph { open: true }), Theme::dark().ink)]
    #[case::plate(live(Kind::Plate), Theme::dark().ink_2)]
    #[case::disabled_accent(DISABLED_ACCENT, Theme::dark().ink_3)]
    fn legend_ink_follows_the_key_table(#[case] look: Look, #[case] expected: Hsla) {
        assert_eq!(look.ink(&Theme::dark()), expected);
    }

    #[rstest]
    #[case::disabled_accent_turns_raised(
        DISABLED_ACCENT.resting(&Theme::dark()),
        live(Kind::Raised).resting(&Theme::dark())
    )]
    #[case::latched_rests_pressed(
        live(Kind::Latch { on: true }).resting(&Theme::dark()),
        live(Kind::Latch { on: true }).pressed(&Theme::dark())
    )]
    #[case::accent_ignores_the_pointer(
        live(Kind::Accent).hovered(&Theme::dark()),
        live(Kind::Accent).resting(&Theme::dark())
    )]
    fn faces_match(#[case] face: Face, #[case] expected: Face) {
        assert_eq!(face, expected);
    }

    #[rstest]
    #[case::up(0., live(Kind::Raised).resting(&Theme::dark()))]
    #[case::down(1., live(Kind::Raised).pressed(&Theme::dark()))]
    fn mix_ends_on_either_look(#[case] t: f32, #[case] expected: Face) {
        let theme = Theme::dark();
        let raised = live(Kind::Raised);
        assert_eq!(
            raised.resting(&theme).mix(&raised.pressed(&theme), t),
            expected
        );
    }
}
