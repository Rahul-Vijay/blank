use blank_theme::ActiveTheme;
use gpui::{
    App, Bounds, Corners, IntoElement, RenderOnce, SharedString, Window, canvas, div, fill, point,
    prelude::*, px, size,
};

use crate::charts::{
    ChartSeries, DrawContext, FigureFormat, PlotArea, axis_labels, build_scale, draw_grid,
    draw_header, draw_no_data, draw_x_labels, fitting_labels, series_color,
};

/// A bar chart: one group of bars per label, one bar per series in a group.
#[derive(IntoElement)]
pub struct BarChart {
    title: SharedString,
    labels: Vec<SharedString>,
    series: Vec<ChartSeries>,
    format: FigureFormat,
}

impl BarChart {
    /// Creates a bar chart with a title.
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            labels: Vec::new(),
            series: Vec::new(),
            format: FigureFormat::default(),
        }
    }

    /// Sets the labels along the bottom.
    pub fn labels(mut self, labels: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.labels = labels.into_iter().map(Into::into).collect();
        self
    }

    /// Sets the series drawn in each group.
    pub fn series(mut self, series: impl IntoIterator<Item = ChartSeries>) -> Self {
        self.series = series.into_iter().collect();
        self
    }

    /// Sets how the chart writes its figures.
    pub fn format(mut self, format: FigureFormat) -> Self {
        self.format = format;
        self
    }
}

impl RenderOnce for BarChart {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors;
        let BarChart {
            title,
            labels,
            series,
            format,
        } = self;
        div()
            .relative()
            .w_full()
            .h_full()
            .min_w_0()
            .min_h(px(160.0))
            .overflow_hidden()
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, cx| {
                        let ctx = DrawContext {
                            bounds,
                            colors: &colors,
                            format: &format,
                        };
                        draw_bar_chart(&ctx, &title, &labels, &series, window, cx);
                    },
                )
                .absolute()
                .top_0()
                .left_0()
                .w_full()
                .h_full(),
            )
    }
}

/// Draws a whole bar chart in `ctx.bounds`.
fn draw_bar_chart(
    ctx: &DrawContext<'_>,
    title: &str,
    labels: &[SharedString],
    series: &[ChartSeries],
    window: &mut Window,
    cx: &mut App,
) {
    let mut minimum = f64::INFINITY;
    let mut maximum = f64::NEG_INFINITY;
    let mut has_value = false;
    for item in series {
        for value in item.values.iter().take(labels.len()) {
            if value.is_finite() {
                has_value = true;
                minimum = minimum.min(*value);
                maximum = maximum.max(*value);
            }
        }
    }
    if !has_value || labels.is_empty() || series.is_empty() {
        draw_no_data(window, cx, ctx.bounds, title, ctx.colors);
        return;
    }

    let header_bottom = draw_header(window, cx, ctx.bounds, title, series, ctx.colors);
    let drawing_top = header_bottom + px(12.0);

    let scale = build_scale(minimum, maximum, true);
    let axis = axis_labels(&scale, ctx.format, window, ctx.colors);
    let plot = PlotArea {
        left: ctx.bounds.left() + axis.width,
        right: ctx.bounds.right(),
        top: drawing_top,
        bottom: (ctx.bounds.bottom() - px(22.0)).max(drawing_top + px(1.0)),
    };
    draw_grid(window, cx, ctx, plot, &axis, &scale);
    let plot_width = (plot.right - plot.left).max(px(0.0));
    if plot_width <= px(0.0) {
        return;
    }

    let count = labels.len();
    let series_count = series.len();
    let width = f32::from(plot_width);
    let pair_gap = if series_count > 1 { 2.0_f32 } else { 0.0_f32 };
    let group_width_for =
        |bar: f32| bar * series_count as f32 + pair_gap * series_count.saturating_sub(1) as f32;
    let slots = 1.5 * count as f32 - 0.5;
    let max_group_width = width / slots;
    let fit_bar =
        (max_group_width - pair_gap * series_count.saturating_sub(1) as f32) / series_count as f32;
    let (bar_width, visible) = if fit_bar >= 1.0 {
        (fit_bar.min(44.0), 0..count)
    } else {
        let visible = fitting_labels(count, width, 1.5 * group_width_for(1.0));
        (1.0_f32, visible)
    };
    let visible_count = visible.len();
    if visible_count == 0 {
        return;
    }
    let group_width = group_width_for(bar_width);
    let group_step = group_width * 1.5;
    let total_width = group_width + group_step * (visible_count as f32 - 1.0);
    let start_x = plot.left + px((width - total_width) * 0.5);
    let zero_y = plot.y_for(0.0, &scale);
    let mut centers = Vec::with_capacity(visible_count);
    for (local_index, original_index) in visible.clone().enumerate() {
        let group_x = start_x + px(local_index as f32 * group_step);
        centers.push(group_x + px(group_width * 0.5));
        for (series_index, item) in series.iter().enumerate() {
            let Some(value) = item.values.get(original_index).copied() else {
                continue;
            };
            if !value.is_finite() || value == 0.0 {
                continue;
            }
            let y = plot.y_for(value, &scale);
            let (top, bottom) = if y <= zero_y {
                (y, zero_y)
            } else {
                (zero_y, y)
            };
            let height = bottom - top;
            if height <= px(0.0) {
                continue;
            }
            let radius = px(2.0_f32.min(f32::from(height) * 0.5));
            let corners = if value > 0.0 {
                Corners {
                    top_left: radius,
                    top_right: radius,
                    bottom_right: px(0.0),
                    bottom_left: px(0.0),
                }
            } else {
                Corners {
                    top_left: px(0.0),
                    top_right: px(0.0),
                    bottom_right: radius,
                    bottom_left: radius,
                }
            };
            let bar = Bounds::new(
                point(
                    group_x + px(series_index as f32 * (bar_width + pair_gap)),
                    top,
                ),
                size(px(bar_width), height),
            );
            window.paint_quad(
                fill(bar, series_color(ctx.colors, item, series_index)).corner_radii(corners),
            );
        }
    }
    draw_x_labels(
        window,
        cx,
        &labels[visible],
        &centers,
        plot,
        plot.bottom + px(6.0),
        ctx.colors,
    );
}
