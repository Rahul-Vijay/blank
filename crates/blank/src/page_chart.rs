//! How a chart block on a page is drawn.

use blank_core::{ChartColor as CoreChartColor, ChartSeries as CoreChartSeries, ChartShape};
use blank_ui::{BarChart, ChartColor, ChartSeries, LineChart, ShareChart};
use gpui::{AnyElement, IntoElement, div, prelude::*, px};

/// A chart colour handed from a chart block to its drawing.
fn chart_color(color: CoreChartColor) -> ChartColor {
    match color {
        CoreChartColor::Blue => ChartColor::Blue,
        CoreChartColor::Amber => ChartColor::Amber,
        CoreChartColor::Teal => ChartColor::Teal,
        CoreChartColor::Red => ChartColor::Red,
        CoreChartColor::Violet => ChartColor::Violet,
        CoreChartColor::Green => ChartColor::Green,
        CoreChartColor::Grey => ChartColor::Grey,
    }
}

/// A chart block, drawn as bars, a line or a share of a whole.
pub(crate) fn chart_block(
    index: usize,
    shape: ChartShape,
    title: String,
    labels: Vec<String>,
    core_series: &[CoreChartSeries],
    core_colors: &[Option<CoreChartColor>],
    height: f32,
) -> AnyElement {
    let series: Vec<ChartSeries> = core_series
        .iter()
        .map(|series| {
            let values: Vec<f64> = series
                .values
                .iter()
                .map(|value| value.as_f64().unwrap_or(0.0))
                .collect();
            let mut chart = ChartSeries::new(series.name.clone(), values);
            if let Some(color) = series.color {
                chart = chart.color(chart_color(color));
            }
            if series.shown.len() == series.values.len() && !series.shown.is_empty() {
                chart.shown_texts(series.shown.clone())
            } else {
                chart
            }
        })
        .collect();
    let colors: Vec<Option<ChartColor>> = core_colors
        .iter()
        .map(|color| color.map(chart_color))
        .collect();
    let chart: AnyElement = match shape {
        ChartShape::Bar => BarChart::new(title)
            .id(("chart", index))
            .labels(labels)
            .series(series)
            .into_any_element(),
        ChartShape::Line => LineChart::new(title)
            .id(("chart", index))
            .labels(labels)
            .series(series)
            .into_any_element(),
        ChartShape::Share | ChartShape::Ring => ShareChart::new(title)
            .id(("chart", index))
            .labels(labels)
            .series(series)
            .colors(colors)
            .into_any_element(),
    };
    let room = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .w_full()
        .child(chart);
    room.h(px(height)).into_any_element()
}
