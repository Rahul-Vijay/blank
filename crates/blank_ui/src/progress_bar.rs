use blank_theme::ActiveTheme;
use gpui::{
    App, Bounds, IntoElement, RenderOnce, SharedString, Window, canvas, div, fill, prelude::*, px,
    size,
};

use crate::TextStyles;

/// How far something is: done of a total.
#[derive(IntoElement)]
pub struct ProgressBar {
    label: SharedString,
    done: f64,
    of: f64,
    note: Option<SharedString>,
}

impl ProgressBar {
    /// Creates a bar for a label and its two figures.
    pub fn new(label: impl Into<SharedString>, done: f64, of: f64) -> Self {
        Self {
            label: label.into(),
            done,
            of,
            note: None,
        }
    }

    /// Adds a quiet note under the track.
    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.note = Some(note.into());
        self
    }
}

/// Writes a non-negative count with digit grouping.
fn grouped(value: f64) -> String {
    let digits = format!("{:.0}", value.max(0.0));
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, ch) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

impl RenderOnce for ProgressBar {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors;
        let ProgressBar {
            label,
            done,
            of,
            note,
        } = self;
        let done = if done.is_finite() { done.max(0.0) } else { 0.0 };
        let of = if of.is_finite() { of.max(0.0) } else { 0.0 };
        let shown_done = if of == 0.0 { 0.0 } else { done };
        let complete = of > 0.0 && done >= of;
        let fraction = if of > 0.0 {
            (done / of).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let words = format!("{} of {}", grouped(shown_done), grouped(of));
        let fill_color = if complete { colors.emerald } else { colors.ink };

        let mut root = div()
            .flex()
            .flex_col()
            .w_full()
            .min_w_0()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .min_w_0()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_body()
                            .text_color(colors.ink)
                            .child(label),
                    )
                    .child(
                        div()
                            .flex_none()
                            .whitespace_nowrap()
                            .text_meta()
                            .text_color(colors.ink_3)
                            .child(words),
                    ),
            )
            .child(
                div().mt(px(8.0)).w_full().child(
                    canvas(
                        |_, _, _| (),
                        move |bounds: Bounds<gpui::Pixels>, (), window, _| {
                            window.paint_quad(fill(bounds, colors.pressed).corner_radii(px(3.0)));
                            if fraction > 0.0 {
                                let width = bounds.size.width * fraction as f32;
                                if width > px(0.0) {
                                    let filled =
                                        Bounds::new(bounds.origin, size(width, bounds.size.height));
                                    window
                                        .paint_quad(fill(filled, fill_color).corner_radii(px(3.0)));
                                }
                            }
                        },
                    )
                    .w_full()
                    .h(px(6.0)),
                ),
            );

        if let Some(note) = note {
            root = root.child(
                div()
                    .mt(px(4.0))
                    .min_w_0()
                    .truncate()
                    .text_meta()
                    .text_color(colors.ink_3)
                    .child(note),
            );
        }
        root
    }
}
