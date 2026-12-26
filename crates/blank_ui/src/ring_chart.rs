use blank_theme::ActiveTheme;
use gpui::{
    App, Bounds, Hsla, IntoElement, PathBuilder, Pixels, Point, RenderOnce, SharedString,
    TextAlign, Window, canvas, div, point, prelude::*, px,
};

use crate::charts::{BODY, ChartColor, ChartSeries, draw_title, shape_line};
use crate::share_chart::share_color;

const MAX_DIAMETER: f32 = 200.0;
const MIN_BAND: f32 = 14.0;

/// A ring showing how a whole splits into parts, from the first series.
#[derive(IntoElement)]
pub struct RingChart {
    title: SharedString,
    labels: Vec<SharedString>,
    series: Vec<ChartSeries>,
    colors: Vec<Option<ChartColor>>,
}

impl RingChart {
    /// Creates a ring chart with a title.
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            labels: Vec::new(),
            series: Vec::new(),
            colors: Vec::new(),
        }
    }

    /// Sets the label of each part.
    pub fn labels(mut self, labels: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.labels = labels.into_iter().map(Into::into).collect();
        self
    }

    /// Sets the series; the ring chart uses the first one only.
    pub fn series(mut self, series: impl IntoIterator<Item = ChartSeries>) -> Self {
        self.series = series.into_iter().collect();
        self
    }

    /// Sets the colour of each part, one for each label in the labels' order. A part
    /// without a named colour takes the next of the six, then grey.
    pub fn colors(mut self, colors: impl IntoIterator<Item = Option<ChartColor>>) -> Self {
        self.colors = colors.into_iter().collect();
        self
    }
}

impl RenderOnce for RingChart {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors;
        let RingChart {
            title,
            labels,
            series,
            colors: chosen,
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
                    |bounds, window, _| window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal),
                    move |bounds, _hitbox, window, cx| {
                        draw_ring_chart(
                            &colors, bounds, &title, &labels, &series, &chosen, window, cx,
                        );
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

/// Draws a whole ring chart in `bounds`.
#[allow(clippy::too_many_arguments)]
fn draw_ring_chart(
    colors: &blank_theme::ThemeColors,
    bounds: Bounds<Pixels>,
    title: &str,
    labels: &[SharedString],
    series: &[ChartSeries],
    chosen: &[Option<ChartColor>],
    window: &mut Window,
    cx: &mut App,
) {
    let mut parts: Vec<(f64, Hsla)> = Vec::new();
    if let Some(first) = series.first() {
        for (index, value) in first.values.iter().take(labels.len()).enumerate() {
            if value.is_finite() && *value > 0.0 {
                let color = share_color(colors, chosen, parts.len(), index);
                parts.push((*value, color));
            }
        }
    }
    let total: f64 = parts.iter().map(|part| part.0).sum();
    if !total.is_finite() || total <= 0.0 {
        parts.clear();
    }
    let title_bottom = draw_title(window, cx, bounds, title, colors);
    if parts.is_empty() {
        let line = shape_line(window, "No data yet.", BODY, colors.soft);
        let _ = line.paint(
            point(bounds.left(), title_bottom + px(8.0)),
            px(BODY.line_height),
            TextAlign::Left,
            None,
            window,
            cx,
        );
        return;
    }
    let room_height = f32::from((bounds.bottom() - title_bottom).max(px(0.0)));
    let room_width = f32::from(bounds.size.width.max(px(0.0)));
    let diameter = room_height.min(MAX_DIAMETER).min(room_width).max(0.0);
    let ring_top = f32::from(title_bottom) + ((room_height - diameter) * 0.5).max(0.0);
    let center_x = f32::from(bounds.left()) + diameter * 0.5;
    let center_y = ring_top + diameter * 0.5;
    let outer = diameter * 0.5;
    let band = (diameter / 6.0).max(MIN_BAND).min(outer);
    let radius = (outer - band * 0.5).max(0.0);
    let count = parts.len() as f32;
    let gap = if count >= 2.0 && radius > 0.0 {
        2.0 / radius
    } else {
        0.0
    };
    let usable = (std::f32::consts::TAU - gap * count).max(0.0);
    let mut cursor = gap * 0.5;
    for (value, color) in &parts {
        let span = (*value / total) as f32 * usable;
        if span > 0.0
            && let Some(path) =
                ring_part_path(center_x, center_y, radius, band, cursor, cursor + span)
        {
            window.paint_path(path, *color);
        }
        cursor += span + gap;
    }
}

/// A point on a circle, clockwise from the top.
fn ring_point(center_x: f32, center_y: f32, radius: f32, angle: f32) -> Point<Pixels> {
    point(
        px(center_x + radius * angle.sin()),
        px(center_y - radius * angle.cos()),
    )
}

/// The stroked path of one ring part, clockwise from the top between `start` and `end`.
fn ring_part_path(
    center_x: f32,
    center_y: f32,
    radius: f32,
    band: f32,
    start: f32,
    end: f32,
) -> Option<gpui::Path> {
    if end <= start || radius <= 0.0 {
        return None;
    }
    let mut builder = PathBuilder::stroke(px(band));
    builder.move_to(ring_point(center_x, center_y, radius, start));
    let sweep = end - start;
    let at = |angle: f32| ring_point(center_x, center_y, radius, angle);
    let radii = point(px(radius), px(radius));
    if sweep > std::f32::consts::PI {
        builder.arc_to(radii, px(0.0), false, true, at(start + sweep * 0.5));
    }
    builder.arc_to(radii, px(0.0), false, true, at(end));
    builder.build().ok()
}
