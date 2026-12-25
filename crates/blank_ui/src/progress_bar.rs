use blank_theme::ActiveTheme;
use gpui::{
    App, Bounds, IntoElement, RenderOnce, SharedString, Window, canvas, div, fill, prelude::*, px,
    relative, size,
};

use crate::TextStyles;
use crate::charts::{FigureFormat, format_figure_with};
use crate::sizes::CORNER_MARK;

/// A bare progress line: a 3 px track with rounded ends and its filled part.
#[derive(IntoElement)]
pub struct ProgressLine {
    fraction: f32,
}

impl ProgressLine {
    /// Creates a line filled to `fraction`, from 0 to 1.
    pub fn new(fraction: f32) -> Self {
        Self { fraction }
    }
}

impl RenderOnce for ProgressLine {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors;
        let fraction = if self.fraction.is_finite() {
            self.fraction.clamp(0.0, 1.0)
        } else {
            0.0
        };
        div()
            .w_full()
            .h(px(3.0))
            .rounded(px(2.0))
            .bg(colors.bone)
            .overflow_hidden()
            .child(
                div()
                    .h_full()
                    .w(relative(fraction))
                    .rounded(px(2.0))
                    .bg(colors.main),
            )
    }
}

/// How far something is: done of a total.
#[derive(IntoElement)]
pub struct ProgressBar {
    label: SharedString,
    done: f64,
    of: f64,
    unit: Option<SharedString>,
    note: Option<SharedString>,
}

impl ProgressBar {
    /// Creates a bar for a label and its two figures.
    pub fn new(label: impl Into<SharedString>, done: f64, of: f64) -> Self {
        Self {
            label: label.into(),
            done,
            of,
            unit: None,
            note: None,
        }
    }

    /// Adds the unit the two figures are counted in, such as `MB`.
    pub fn unit(mut self, unit: impl Into<SharedString>) -> Self {
        self.unit = Some(unit.into());
        self
    }

    /// Adds a quiet note under the track.
    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.note = Some(note.into());
        self
    }
}

/// Writes a non-negative figure with digit grouping, with one decimal when it is not whole.
fn figure_text(value: f64) -> String {
    let decimals = if value.fract() == 0.0 { 0 } else { 1 };
    format_figure_with(value, &FigureFormat::new(), decimals)
}

impl RenderOnce for ProgressBar {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors;
        let ProgressBar {
            label,
            done,
            of,
            unit,
            note,
        } = self;
        let done = if done.is_finite() { done.max(0.0) } else { 0.0 };
        let of = if of.is_finite() { of.max(0.0) } else { 0.0 };
        let shown_done = if of == 0.0 { 0.0 } else { done };
        let fraction = if of > 0.0 {
            (done / of).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let words = match unit {
            // A size that is not known yet says nothing rather than "0 of 0".
            Some(_) if of == 0.0 => String::new(),
            Some(unit) => format!("{} of {} {unit}", figure_text(shown_done), figure_text(of)),
            None => format!("{} of {}", figure_text(shown_done), figure_text(of)),
        };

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
                            .text_color(colors.soft)
                            .child(words),
                    ),
            )
            .child(
                div().mt(px(8.0)).w_full().child(
                    canvas(
                        |_, _, _| (),
                        move |bounds: Bounds<gpui::Pixels>, (), window, _| {
                            window.paint_quad(
                                fill(bounds, colors.line).corner_radii(px(CORNER_MARK)),
                            );
                            if fraction > 0.0 {
                                let width = bounds.size.width * fraction as f32;
                                if width > px(0.0) {
                                    let filled =
                                        Bounds::new(bounds.origin, size(width, bounds.size.height));
                                    window.paint_quad(
                                        fill(filled, colors.now).corner_radii(px(CORNER_MARK)),
                                    );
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
                    .text_color(colors.soft)
                    .child(note),
            );
        }
        root
    }
}
