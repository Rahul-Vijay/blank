use blank_theme::ActiveTheme;
use gpui::{
    App, Bounds, IntoElement, LineCap, LineJoin, PathBuilder, PathStyle, Pixels, RenderOnce,
    SharedString, StrokeOptions, Window, canvas, div, fill, point, prelude::*, px, size,
};

use crate::charts::{
    ChartSeries, DrawContext, FigureFormat, PlotArea, axis_labels, build_scale, draw_grid,
    draw_legend, draw_no_data, draw_title, draw_x_labels, fitting_labels, series_color,
};

/// A line chart: one line per series through its values in label order.
#[derive(IntoElement)]
pub struct LineChart {
    title: SharedString,
    labels: Vec<SharedString>,
    series: Vec<ChartSeries>,
    format: FigureFormat,
}

impl LineChart {
    /// Creates a line chart with a title.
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

    /// Sets the series drawn as lines.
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

impl RenderOnce for LineChart {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors;
        let LineChart {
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
                        draw_line_chart(&ctx, &title, &labels, &series, window, cx);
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

/// Draws a whole line chart in `ctx.bounds`.
fn draw_line_chart(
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

    let title_bottom = draw_title(window, cx, ctx.bounds, title, ctx.colors);
    let mut drawing_top = title_bottom + px(12.0);
    if series.len() > 1 {
        let legend_bottom = draw_legend(
            window,
            cx,
            ctx.bounds,
            title_bottom + px(6.0),
            series,
            ctx.colors,
        );
        drawing_top = legend_bottom + px(12.0);
    }

    let scale = build_scale(minimum, maximum, false);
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
    let width = f32::from(plot_width);
    let inset = px(4.0_f32.min(width * 0.5));
    let usable = (plot_width - inset * 2.0).max(px(0.0));
    let visible = fitting_labels(count, f32::from(usable) + 1.0, 1.0);
    let visible_count = visible.len();
    if visible_count == 0 {
        return;
    }
    let xs: Vec<Pixels> = if visible_count == 1 {
        vec![plot.left + plot_width * 0.5]
    } else {
        (0..visible_count)
            .map(|index| {
                let fraction = index as f32 / (visible_count - 1) as f32;
                plot.left + inset + usable * fraction
            })
            .collect()
    };
    for (series_index, item) in series.iter().enumerate() {
        let color = series_color(ctx.colors, series_index);
        let mut builder =
            PathBuilder::stroke(px(1.5)).with_style(PathStyle::Stroke(StrokeOptions {
                line_width: 1.5,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Default::default()
            }));
        let mut started = false;
        for (local_index, x) in xs.iter().copied().enumerate() {
            let index = visible.start + local_index;
            let value = item
                .values
                .get(index)
                .copied()
                .filter(|value| value.is_finite());
            if let Some(value) = value {
                let position = point(x, plot.y_for(value, &scale));
                if started {
                    builder.line_to(position);
                } else {
                    builder.move_to(position);
                    started = true;
                }
            } else {
                started = false;
            }
        }
        if let Ok(path) = builder.build() {
            window.paint_path(path, color);
        }
        if count <= 24 {
            for (local_index, x) in xs.iter().copied().enumerate() {
                let index = visible.start + local_index;
                let Some(value) = item
                    .values
                    .get(index)
                    .copied()
                    .filter(|value| value.is_finite())
                else {
                    continue;
                };
                let y = plot.y_for(value, &scale);
                let dot = Bounds::new(point(x - px(3.0), y - px(3.0)), size(px(6.0), px(6.0)));
                window.paint_quad(fill(dot, color).corner_radii(px(3.0)));
            }
        }
    }
    draw_x_labels(
        window,
        cx,
        &labels[visible],
        &xs,
        plot,
        plot.bottom + px(6.0),
        ctx.colors,
    );
}
