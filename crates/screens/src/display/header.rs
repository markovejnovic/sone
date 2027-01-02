use gpui::{
    Bounds, Div, FontWeight, ParentElement as _, Pixels, SharedString, Styled as _, Window, div, px,
};
use sone_kit::theme::Theme;

use crate::{frame::place, text};

pub struct Header {
    pub name: SharedString,
    pub center_x: Option<Pixels>,
    pub others: Option<SharedString>,
    pub size: Pixels,
    pub line_height: Pixels,
}

impl Header {
    // Mac window controls and the iPhone's two header keys leave less room for a pair.
    const fn keep_primary(&self) -> bool {
        self.center_x.is_some() || cfg!(target_os = "ios")
    }

    pub fn draw(mut self, bounds: Bounds<Pixels>, theme: &Theme, window: &Window) -> Div {
        let others = self
            .others
            .as_ref()
            .map(|s| SharedString::from(format!(" {s}")));
        // Try a slightly smaller title before truncating either room name.
        if self.keep_primary()
            && let Some(second) = &others
        {
            let pair: [(&str, FontWeight); 2] = [
                (&self.name, FontWeight::SEMIBOLD),
                (second, FontWeight::MEDIUM),
            ];
            for size in [self.size, px(14.), px(13.)] {
                if text::prose_width(&pair, size, window).ceil() + px(1.) <= bounds.size.width {
                    self.size = size;
                    break;
                }
            }
        }
        let members = others.as_ref().map_or(px(0.), |s| {
            text::prose_width(&[(s, FontWeight::MEDIUM)], self.size, window).ceil()
        });
        let name = if self.keep_primary() {
            text::prose_width(&[(&self.name, FontWeight::SEMIBOLD)], self.size, window)
        } else {
            px(0.)
        };
        let available = bounds.size.width;
        let mut room_w = available - members;
        if self.keep_primary() {
            room_w = room_w.max(name.min(px(text::NAME_KEEPS))).min(available);
        }
        let room = text::fit(&self.name, room_w, self.size, FontWeight::SEMIBOLD, window);
        let mut title = self.title(room, others, theme);
        if let Some(center) = self.center_x {
            // Center in the window, stopping short of the back and settings buttons.
            let width = name.ceil() + members;
            let inset = (center - bounds.left() - width / 2.)
                .clamp(px(0.), (available - width).max(px(0.)));
            title = title.ml(inset).relative().top(px(0.5));
        }
        place(div(), bounds).flex().items_center().child(title)
    }

    fn title(&self, room: SharedString, others: Option<SharedString>, theme: &Theme) -> Div {
        let label = |primary| {
            if primary {
                div().flex_none()
            } else {
                div().min_w(px(0.)).truncate()
            }
        };
        div()
            .flex_1()
            .flex()
            .min_w(px(0.))
            .whitespace_nowrap()
            .text_size(self.size)
            .line_height(self.line_height)
            .child(
                label(self.keep_primary())
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.ink)
                    .child(room),
            )
            .children(others.map(|others| {
                label(!self.keep_primary())
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.ink_2)
                    .child(others)
            }))
    }
}
