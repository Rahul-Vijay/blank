use std::cmp::Ordering;

use blank_theme::ActiveTheme;
use gpui::{
    App, Bounds, FontWeight, Hsla, IntoElement, RenderOnce, SharedString, TextAlign, Window,
    canvas, div, fill, point, prelude::*, px, size,
};

use crate::charts::{
    BODY, ChartSeries, ChartText, DrawContext, FigureFormat, META, draw_title, ellipsize,
    shape_line, text_width,
};

/// A flat bar showing how a whole splits into parts, from the first series.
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

/// One part shown in the bar and in its key.
struct SharePart {
    label: SharedString,
    value: f64,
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

/// The height of the share bar.
const PART_HEIGHT: f32 = 28.0;
/// The gap between two parts of the bar.
const PART_GAP: f32 = 2.0;
/// The corner of a part of the bar.
const PART_CORNER: f32 = 3.0;
/// The side of a key square.
const KEY_SQUARE: f32 = 8.0;
/// The gap between a key square and its words.
const KEY_TEXT_GAP: f32 = 6.0;
/// The gap between two key entries.
const KEY_ENTRY_GAP: f32 = 14.0;
/// The colour of the part at `index`: now, mid and past first, then the further series.
fn share_color(colors: &blank_theme::ThemeColors, index: usize) -> Hsla {
    match index % 6 {
        0 => colors.now,
        1 => colors.mid,
        2 => colors.past,
        3 => colors.then,
        4 => colors.wait_mark,
        _ => colors.wait_line,
    }
}

/// The percent text inside a part of the bar: 13/18 medium.
const PART_TEXT: ChartText = ChartText {
    size: 13.0,
    line_height: 18.0,
    weight: FontWeight::MEDIUM,
};

/// Draws a whole share chart in `ctx.bounds`.
fn draw_share_chart(
    ctx: &DrawContext<'_>,
    title: &str,
    labels: &[SharedString],
    series: &[ChartSeries],
    window: &mut Window,
    cx: &mut App,
) {
    let mut raw: Vec<(SharedString, f64)> = Vec::new();
    if let Some(first) = series.first() {
        for (index, label) in labels.iter().enumerate() {
            let value = first.values.get(index).copied().unwrap_or(f64::NAN);
            if value.is_finite() && value > 0.0 {
                raw.push((label.clone(), value));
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
        for (index, (label, value)) in raw.into_iter().enumerate() {
            if kept[index] {
                parts.push(SharePart {
                    label,
                    value,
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
                percent: 0,
            });
        }
    } else {
        for (label, value) in raw {
            parts.push(SharePart {
                label,
                value,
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
    let room_width = ctx.bounds.size.width;
    if parts.is_empty() {
        let line = shape_line(window, "No data yet.", BODY, ctx.colors.soft);
        let _ = line.paint(
            point(ctx.bounds.left(), title_bottom + px(8.0)),
            px(BODY.line_height),
            TextAlign::Left,
            None,
            window,
            cx,
        );
        return;
    }

    let bar_top = title_bottom + px(14.0);
    let gaps_total = PART_GAP * parts.len().saturating_sub(1) as f32;
    let usable_width = (room_width - px(gaps_total)).max(px(0.0));
    let mut left = ctx.bounds.left();
    for (index, part) in parts.iter().enumerate() {
        let fraction = (part.value / total).clamp(0.0, 1.0) as f32;
        let width = px(f32::from(usable_width) * fraction);
        if width > px(0.0) {
            let fill_color = share_color(ctx.colors, index);
            let part_bounds = Bounds::new(point(left, bar_top), size(width, px(PART_HEIGHT)));
            window.paint_quad(fill(part_bounds, fill_color).corner_radii(px(PART_CORNER)));
            let text_color = match index {
                0 => ctx.colors.on,
                1 => ctx.colors.on_mid,
                _ => ctx.colors.ink,
            };
            let label = format!("{}%", part.percent);
            let label_width = text_width(window, &label, PART_TEXT, text_color);
            if label_width + px(12.0) <= width {
                let line = shape_line(window, &label, PART_TEXT, text_color);
                let text_y = bar_top + px(((PART_HEIGHT - PART_TEXT.line_height) * 0.5).max(0.0));
                let _ = line.paint(
                    point(left + px(9.0), text_y),
                    px(PART_TEXT.line_height),
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                );
            }
        }
        left += width + px(PART_GAP);
    }

    let key_top = bar_top + px(PART_HEIGHT) + px(8.0);
    let entry_gap = px(KEY_ENTRY_GAP);
    let text_offset = px(KEY_SQUARE + KEY_TEXT_GAP);
    let mut x = ctx.bounds.left();
    let mut y = key_top;
    for (index, part) in parts.iter().enumerate() {
        let max_label = (room_width - text_offset).max(px(0.0));
        let name = ellipsize(window, &part.label, max_label, META, ctx.colors.soft);
        let width = text_offset + text_width(window, &name, META, ctx.colors.soft);
        if x > ctx.bounds.left() && x + width > ctx.bounds.right() {
            x = ctx.bounds.left();
            y += px(META.line_height);
        }
        let square_top = y + px(((META.line_height - KEY_SQUARE) * 0.5).max(0.0));
        window.paint_quad(
            fill(
                Bounds::new(point(x, square_top), size(px(KEY_SQUARE), px(KEY_SQUARE))),
                share_color(ctx.colors, index),
            )
            .corner_radii(px(2.0)),
        );
        let line = shape_line(window, &name, META, ctx.colors.soft);
        let _ = line.paint(
            point(x + text_offset, y),
            px(META.line_height),
            TextAlign::Left,
            None,
            window,
            cx,
        );
        x += width + entry_gap;
    }
}
