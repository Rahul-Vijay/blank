use std::cmp::Ordering;

use blank_theme::ActiveTheme;
use gpui::{
    App, Bounds, IntoElement, Path, PathBuilder, Pixels, Point, RenderOnce, SharedString,
    TextAlign, Window, canvas, div, fill, point, prelude::*, px, size,
};

use crate::charts::{
    BODY, ChartSeries, DrawContext, FigureFormat, META, TITLE, draw_title, ellipsize,
    format_figure_with, series_color, shape_line, text_width,
};

/// A ring chart showing how a whole splits into parts, from the first series.
#[derive(IntoElement)]
pub struct ShareChart {
    title: SharedString,
    labels: Vec<SharedString>,
    series: Vec<ChartSeries>,
    format: FigureFormat,
}

impl ShareChart {
    /// Creates a share chart with a title.
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            labels: Vec::new(),
            series: Vec::new(),
            format: FigureFormat::default(),
        }
    }

    /// Sets the label of each part.
    pub fn labels(mut self, labels: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.labels = labels.into_iter().map(Into::into).collect();
        self
    }

    /// Sets the series; the share chart uses the first one only.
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

impl RenderOnce for ShareChart {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors;
        let ShareChart {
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
                        draw_share_chart(&ctx, &title, &labels, &series, window, cx);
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

/// One part shown around the ring and in its legend.
struct SharePart {
    label: SharedString,
    value: f64,
    shown: Option<SharedString>,
    percent: u32,
}

/// Whole percents of the values that add up to 100 exactly.
fn whole_percents(values: &[f64]) -> Vec<u32> {
    let total: f64 = values.iter().sum();
    if !total.is_finite() || total <= 0.0 {
        return vec![0; values.len()];
    }
    let exact: Vec<f64> = values.iter().map(|value| value / total * 100.0).collect();
    let mut floors: Vec<u32> = exact
        .iter()
        .map(|percent| percent.floor().max(0.0) as u32)
        .collect();
    let mut remaining = 100i64 - floors.iter().map(|&value| i64::from(value)).sum::<i64>();
    let mut order: Vec<usize> = (0..values.len()).collect();
    order.sort_by(|&a, &b| {
        let fraction_a = exact[a] - exact[a].floor();
        let fraction_b = exact[b] - exact[b].floor();
        fraction_b
            .partial_cmp(&fraction_a)
            .unwrap_or(Ordering::Equal)
            .then(a.cmp(&b))
    });
    if remaining > 0 && !order.is_empty() {
        let mut cursor = 0usize;
        while remaining > 0 {
            floors[order[cursor % order.len()]] += 1;
            cursor += 1;
            remaining -= 1;
        }
    } else if remaining < 0 && !order.is_empty() {
        let mut cursor = 0usize;
        let mut guard = 0usize;
        while remaining < 0 && guard < order.len() * 100 {
            let index = order[cursor % order.len()];
            if floors[index] > 0 {
                floors[index] -= 1;
                remaining += 1;
            }
            cursor += 1;
            guard += 1;
        }
    }
    floors
}

/// Builds the filled path of a ring segment from `start` to `end` as fractions of a whole,
/// starting at 12 o'clock and moving clockwise.
fn annular_path(
    center: Point<Pixels>,
    outer: Pixels,
    inner: Pixels,
    start: f64,
    end: f64,
) -> Option<Path> {
    let outer_f = f32::from(outer);
    let inner_f = f32::from(inner);
    let cx = f32::from(center.x);
    let cy = f32::from(center.y);
    let sweep = (end - start) * std::f64::consts::TAU;
    let full = sweep.abs() >= std::f64::consts::TAU - 1e-6;
    let mut builder = PathBuilder::fill();
    if full {
        let steps = 180usize;
        for index in 0..steps {
            let angle =
                -std::f64::consts::FRAC_PI_2 + index as f64 / steps as f64 * std::f64::consts::TAU;
            let position = point(
                px(cx + outer_f * angle.cos() as f32),
                px(cy + outer_f * angle.sin() as f32),
            );
            if index == 0 {
                builder.move_to(position);
            } else {
                builder.line_to(position);
            }
        }
        builder.close();
        if inner_f > 0.0 {
            for index in 0..steps {
                let angle = -std::f64::consts::FRAC_PI_2
                    + index as f64 / steps as f64 * std::f64::consts::TAU;
                let position = point(
                    px(cx + inner_f * angle.cos() as f32),
                    px(cy + inner_f * angle.sin() as f32),
                );
                if index == 0 {
                    builder.move_to(position);
                } else {
                    builder.line_to(position);
                }
            }
            builder.close();
        }
    } else {
        let steps = (((sweep.abs() / std::f64::consts::TAU) * 180.0).ceil() as usize).max(2);
        for index in 0..=steps {
            let fraction = start + (end - start) * index as f64 / steps as f64;
            let angle = -std::f64::consts::FRAC_PI_2 + fraction * std::f64::consts::TAU;
            let position = point(
                px(cx + outer_f * angle.cos() as f32),
                px(cy + outer_f * angle.sin() as f32),
            );
            if index == 0 {
                builder.move_to(position);
            } else {
                builder.line_to(position);
            }
        }
        if inner_f > 0.0 {
            for index in (0..=steps).rev() {
                let fraction = start + (end - start) * index as f64 / steps as f64;
                let angle = -std::f64::consts::FRAC_PI_2 + fraction * std::f64::consts::TAU;
                let position = point(
                    px(cx + inner_f * angle.cos() as f32),
                    px(cy + inner_f * angle.sin() as f32),
                );
                builder.line_to(position);
            }
        } else {
            builder.line_to(point(px(cx), px(cy)));
        }
        builder.close();
    }
    builder.build().ok()
}

/// Paints one ring segment in `color`.
fn paint_segment(
    window: &mut Window,
    center: Point<Pixels>,
    outer: Pixels,
    inner: Pixels,
    start: f64,
    end: f64,
    color: gpui::Hsla,
) {
    if let Some(path) = annular_path(center, outer, inner, start, end) {
        window.paint_path(path, color);
    }
}

/// Draws a whole share chart in `ctx.bounds`.
fn draw_share_chart(
    ctx: &DrawContext<'_>,
    title: &str,
    labels: &[SharedString],
    series: &[ChartSeries],
    window: &mut Window,
    cx: &mut App,
) {
    let mut raw: Vec<(SharedString, f64, Option<SharedString>)> = Vec::new();
    if let Some(first) = series.first() {
        for (index, label) in labels.iter().enumerate() {
            let value = first.values.get(index).copied().unwrap_or(f64::NAN);
            if value.is_finite() && value > 0.0 {
                let shown = first
                    .shown
                    .as_ref()
                    .and_then(|shown| shown.get(index))
                    .cloned()
                    .flatten();
                raw.push((label.clone(), value, shown));
            }
        }
    }
    let mut parts: Vec<SharePart> = Vec::new();
    if raw.len() > 6 {
        let mut order: Vec<usize> = (0..raw.len()).collect();
        order.sort_by(|&a, &b| {
            raw[b]
                .1
                .partial_cmp(&raw[a].1)
                .unwrap_or(Ordering::Equal)
                .then(a.cmp(&b))
        });
        let mut kept = vec![false; raw.len()];
        for &index in order.iter().take(5) {
            kept[index] = true;
        }
        let mut other = 0.0;
        for (index, (label, value, shown)) in raw.into_iter().enumerate() {
            if kept[index] {
                parts.push(SharePart {
                    label,
                    value,
                    shown,
                    percent: 0,
                });
            } else {
                other += value;
            }
        }
        if other > 0.0 && other.is_finite() {
            parts.push(SharePart {
                label: "Other".into(),
                value: other,
                shown: None,
                percent: 0,
            });
        }
    } else {
        for (label, value, shown) in raw {
            parts.push(SharePart {
                label,
                value,
                shown,
                percent: 0,
            });
        }
    }
    let total: f64 = parts.iter().map(|part| part.value).sum();
    if !total.is_finite() || total <= 0.0 {
        parts.clear();
    }
    if !parts.is_empty() {
        let values: Vec<f64> = parts.iter().map(|part| part.value).collect();
        let percents = whole_percents(&values);
        for (part, percent) in parts.iter_mut().zip(percents) {
            part.percent = percent;
        }
    }

    let title_bottom = draw_title(window, cx, ctx.bounds, title, ctx.colors);
    let room_top = title_bottom + px(12.0);
    let room_height = (ctx.bounds.bottom() - room_top).max(px(0.0));
    let room_width = ctx.bounds.size.width;
    let row_count = if parts.is_empty() { 1 } else { parts.len() } as f32;
    let legend_height = px(row_count * BODY.line_height);
    let wide = f32::from(room_width) >= 360.0;

    let (diameter, center, legend_x, legend_y, legend_width) = if wide {
        let room_height_f = f32::from(room_height);
        let diameter = room_height_f.clamp(0.0, 160.0);
        let ring_y = room_top + px((room_height_f - diameter) * 0.5);
        let center = point(
            ctx.bounds.left() + px(diameter * 0.5),
            ring_y + px(diameter * 0.5),
        );
        let legend_x = ctx.bounds.left() + px(diameter + 24.0);
        let legend_width = (ctx.bounds.right() - legend_x).max(px(0.0));
        let min_y = room_top;
        let max_y = (ctx.bounds.bottom() - legend_height).max(min_y);
        let legend_y = (room_top
            + px(((f32::from(room_height) - f32::from(legend_height)) * 0.5).max(0.0)))
        .max(min_y)
        .min(max_y);
        (diameter, center, legend_x, legend_y, legend_width)
    } else {
        let room_width_f = f32::from(room_width);
        let room_height_f = f32::from(room_height);
        let legend_height_f = f32::from(legend_height);
        let available = room_height_f - 24.0 - legend_height_f;
        let diameter = 160.0_f32.min(room_width_f).min(available).max(0.0);
        let stack_height = diameter + 24.0 + legend_height_f;
        let top = room_top + px(((room_height_f - stack_height).max(0.0)) * 0.5);
        let center = point(
            ctx.bounds.left() + px((room_width_f - diameter) * 0.5 + diameter * 0.5),
            top + px(diameter * 0.5),
        );
        let legend_x = ctx.bounds.left();
        let legend_width = room_width;
        let min_y = room_top;
        let max_y = (ctx.bounds.bottom() - legend_height).max(min_y);
        let legend_y = (top + px(diameter + 24.0)).max(min_y).min(max_y);
        (diameter, center, legend_x, legend_y, legend_width)
    };

    if diameter > 0.0 {
        let outer = px(diameter * 0.5);
        let inner = px((diameter * 0.5 - 20.0).max(0.0));
        if parts.is_empty() {
            paint_segment(window, center, outer, inner, 0.0, 1.0, ctx.colors.hairline);
        } else {
            let mut start = 0.0f64;
            for (index, part) in parts.iter().enumerate() {
                let end = if index + 1 == parts.len() {
                    1.0
                } else {
                    start + part.value / total
                };
                paint_segment(
                    window,
                    center,
                    outer,
                    inner,
                    start,
                    end,
                    series_color(ctx.colors, index),
                );
                start = end;
            }
            if parts.len() > 1 {
                let mut cumulative = 0.0f64;
                for (index, part) in parts.iter().enumerate() {
                    cumulative += part.value / total;
                    let fraction = if index + 1 == parts.len() {
                        1.0
                    } else {
                        cumulative
                    };
                    let angle = -std::f64::consts::FRAC_PI_2 + fraction * std::f64::consts::TAU;
                    let nx = angle.cos() as f32;
                    let ny = angle.sin() as f32;
                    let cx_f = f32::from(center.x);
                    let cy_f = f32::from(center.y);
                    let from = point(
                        px(cx_f + nx * f32::from(inner)),
                        px(cy_f + ny * f32::from(inner)),
                    );
                    let to = point(
                        px(cx_f + nx * f32::from(outer)),
                        px(cy_f + ny * f32::from(outer)),
                    );
                    let mut builder = PathBuilder::stroke(px(2.0));
                    builder.move_to(from);
                    builder.line_to(to);
                    if let Ok(path) = builder.build() {
                        window.paint_path(path, ctx.colors.window);
                    }
                }
            }
            if diameter >= 120.0 {
                let total_text = format_figure_with(total, ctx.format, ctx.format.decimal_places());
                let max_width = px((diameter - 40.0).max(0.0));
                let text = ellipsize(window, &total_text, max_width, TITLE, ctx.colors.ink);
                let line = shape_line(window, &text, TITLE, ctx.colors.ink);
                let x = center.x - line.width() * 0.5;
                let y = center.y - px(TITLE.line_height * 0.5);
                let _ = line.paint(
                    point(x, y),
                    px(TITLE.line_height),
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                );
            }
        }
    }

    if parts.is_empty() {
        let line = shape_line(window, "No data yet.", BODY, ctx.colors.ink_3);
        let _ = line.paint(
            point(legend_x, legend_y),
            px(BODY.line_height),
            TextAlign::Left,
            None,
            window,
            cx,
        );
        return;
    }

    let legend_right = legend_x + legend_width;
    for (index, part) in parts.iter().enumerate() {
        let row_y = legend_y + px(index as f32 * BODY.line_height);
        window.paint_quad(
            fill(
                Bounds::new(point(legend_x, row_y + px(6.0)), size(px(8.0), px(8.0))),
                series_color(ctx.colors, index),
            )
            .corner_radii(px(2.0)),
        );
        let figure = match &part.shown {
            Some(text) => text.to_string(),
            None => format_figure_with(part.value, ctx.format, ctx.format.decimal_places()),
        };
        let right_text = format!("{}  {}%", figure, part.percent);
        let right_text: SharedString =
            if text_width(window, &right_text, META, ctx.colors.ink_3) > legend_width {
                ellipsize(window, &right_text, legend_width, META, ctx.colors.ink_3)
            } else {
                right_text.into()
            };
        let right_line = shape_line(window, &right_text, META, ctx.colors.ink_3);
        let right_width = right_line.width();
        let right_x = legend_right - right_width;
        let label_x = legend_x + px(14.0);
        let label_max = (legend_right - right_width - px(12.0) - label_x).max(px(0.0));
        let label_text = ellipsize(window, &part.label, label_max, BODY, ctx.colors.ink);
        let label_line = shape_line(window, &label_text, BODY, ctx.colors.ink);
        let _ = label_line.paint(
            point(label_x, row_y),
            px(BODY.line_height),
            TextAlign::Left,
            None,
            window,
            cx,
        );
        let _ = right_line.paint(
            point(right_x, row_y + px(2.0)),
            px(META.line_height),
            TextAlign::Left,
            None,
            window,
            cx,
        );
    }
}
