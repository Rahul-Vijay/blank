//! How a chart block on a page is drawn.

use blank_core::{ChartColor as CoreChartColor, ChartSeries as CoreChartSeries, ChartShape, Open};
use blank_theme::ThemeColors;
use blank_ui::{BarChart, ChartColor, ChartSeries, LineChart, ShareChart, TextStyles};
use gpui::{AnyElement, Context, IntoElement, div, prelude::*, px};

use crate::{
    actions::OpenRow,
    page::{PageEvent, PageView},
};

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

/// The title line of a chart whose title the page draws, as a short list's heading
/// is drawn. When the title opens something, it is a way in.
fn title_line(
    index: usize,
    title: String,
    opens: Option<&Open>,
    colors: ThemeColors,
    cx: &mut Context<PageView>,
) -> AnyElement {
    let hover = colors.hover;
    let title =
        div()
            .id(("page-chart-title", index))
            .min_w_0()
            .truncate()
            .text_strong()
            .text_color(colors.ink)
            .child(title)
            .when_some(opens.cloned(), move |this, open| {
                let pointer_open = open.clone();
                let enter_open = open;
                this.focusable()
                    .tab_stop(true)
                    .cursor_pointer()
                    .rounded(px(4.0))
                    .hover(move |style| style.bg(hover))
                    .focus(move |style| style.bg(hover))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(PageEvent::Opened(pointer_open.clone()))
                    }))
                    .on_action(cx.listener(move |_, _: &OpenRow, _, cx| {
                        cx.emit(PageEvent::Opened(enter_open.clone()))
                    }))
            });
    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_start()
        .justify_between()
        .gap(px(8.0))
        .child(title)
        .into_any_element()
}

/// A chart block, drawn as bars, a line or a share of a whole.
#[allow(clippy::too_many_arguments)]
pub(crate) fn chart_block(
    index: usize,
    shape: ChartShape,
    title: String,
    labels: Vec<String>,
    core_series: &[CoreChartSeries],
    core_colors: &[Option<CoreChartColor>],
    opens: Option<&Open>,
    height: f32,
    theme: ThemeColors,
    cx: &mut Context<PageView>,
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
    let page_title = opens.is_some();
    let part_title = if page_title {
        String::new()
    } else {
        title.clone()
    };
    let chart: AnyElement = match shape {
        ChartShape::Bar => BarChart::new(part_title)
            .id(("chart", index))
            .labels(labels)
            .series(series)
            .into_any_element(),
        ChartShape::Line => LineChart::new(part_title)
            .id(("chart", index))
            .labels(labels)
            .series(series)
            .into_any_element(),
        ChartShape::Share | ChartShape::Ring => ShareChart::new(part_title)
            .id(("chart", index))
            .labels(labels)
            .series(series)
            .colors(colors)
            .into_any_element(),
    };
    if !page_title {
        let room = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(chart);
        return room.h(px(height)).into_any_element();
    }
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .min_w_0()
        .w_full()
        .h(px(height))
        .child(title_line(index, title, opens, theme, cx))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .child(chart),
        )
        .into_any_element()
}
