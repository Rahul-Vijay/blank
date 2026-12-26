//! How a chart block on a page is drawn.

use blank_core::{
    ChartColor as CoreChartColor, ChartPeriod, ChartSeries as CoreChartSeries, ChartShape,
    ChartTarget as CoreChartTarget, Open,
};
use blank_theme::ThemeColors;
use blank_ui::{
    BarChart, ChartColor, ChartSeries, ChartTarget, FigureFormat, LineChart, RingChart, Segmented,
    ShareChart, TextStyles,
};
use gpui::{AnyElement, Context, Entity, IntoElement, Window, div, prelude::*, px};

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

/// A target handed from a chart block to its drawing.
fn chart_target(target: &CoreChartTarget) -> ChartTarget {
    let mut drawn = ChartTarget::new(target.value.as_f64().unwrap_or(0.0));
    if let Some(label) = &target.label {
        drawn = drawn.label(label.clone());
    }
    if !target.shown.is_empty() {
        drawn = drawn.shown(target.shown.clone());
    }
    drawn
}

/// The title line of a chart whose title the page draws, as a short list's heading
/// is drawn. When the title opens something, it is a way in.
fn title_line(
    index: usize,
    title: String,
    opens: Option<&Open>,
    switch: Option<Entity<Segmented>>,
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
    let mut line = div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_start()
        .justify_between()
        .gap(px(8.0))
        .child(title);
    if let Some(switch) = switch {
        line = line.child(div().flex_none().child(switch));
    }
    line.into_any_element()
}

/// Calls the page's event for the label `index` when its entry opens something.
fn open_label(
    entries: Vec<Option<Open>>,
    cx: &mut Context<PageView>,
) -> impl Fn(usize, &mut Window, &mut gpui::App) + 'static {
    cx.processor(move |_: &mut PageView, index: usize, _window, cx| {
        if let Some(Some(open)) = entries.get(index) {
            cx.emit(PageEvent::Opened(open.clone()));
        }
    })
}

/// A chart block, drawn as bars, a line or a share of a whole.
#[allow(clippy::too_many_arguments)]
pub(crate) fn chart_block(
    index: usize,
    shape: ChartShape,
    title: String,
    labels: &[String],
    core_series: &[CoreChartSeries],
    core_colors: &[Option<CoreChartColor>],
    format: Option<&str>,
    target: Option<&CoreChartTarget>,
    stacked: bool,
    sideways: bool,
    opens: Option<&Open>,
    opens_each: &[Option<Open>],
    periods: &[ChartPeriod],
    chosen_period: Option<usize>,
    switch: Option<Entity<Segmented>>,
    height: f32,
    theme: ThemeColors,
    cx: &mut Context<PageView>,
) -> AnyElement {
    let has_periods = periods.len() >= 2;
    let period = has_periods.then(|| {
        periods
            .get(chosen_period.unwrap_or(0))
            .unwrap_or(&periods[0])
    });
    let (labels, core_series, opens_each) = match period {
        Some(period) => (
            period.labels.as_slice(),
            period.series.as_slice(),
            period.opens_each.as_slice(),
        ),
        None => (labels, core_series, opens_each),
    };
    let target = period.and_then(|period| period.target.as_ref()).or(target);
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
    let figure_format = format.map(FigureFormat::from_pattern).unwrap_or_default();
    let page_title = has_periods || opens.is_some();
    let part_title = if page_title {
        String::new()
    } else {
        title.clone()
    };
    let labels = labels.to_vec();
    let clicks = opens_each.to_vec();
    let clickable = clicks.iter().any(Option::is_some);
    let chart: AnyElement = match shape {
        ChartShape::Bar => {
            let mut chart = BarChart::new(part_title)
                .id(("chart", index))
                .labels(labels)
                .series(series)
                .format(figure_format.clone())
                .stacked(stacked)
                .sideways(sideways);
            if let Some(target) = target {
                chart = chart.target(chart_target(target));
            }
            if clickable {
                chart = chart.on_click(open_label(clicks.clone(), cx));
            }
            chart.into_any_element()
        }
        ChartShape::Line => {
            let mut chart = LineChart::new(part_title)
                .id(("chart", index))
                .labels(labels)
                .series(series)
                .format(figure_format.clone());
            if let Some(target) = target {
                chart = chart.target(chart_target(target));
            }
            if clickable {
                chart = chart.on_click(open_label(clicks.clone(), cx));
            }
            chart.into_any_element()
        }
        ChartShape::Share => {
            let mut chart = ShareChart::new(part_title)
                .id(("chart", index))
                .labels(labels)
                .series(series)
                .format(figure_format)
                .colors(colors);
            if clickable {
                chart = chart.on_click(open_label(clicks.clone(), cx));
            }
            chart.into_any_element()
        }
        ChartShape::Ring => {
            let mut chart = RingChart::new(part_title)
                .id(("chart", index))
                .labels(labels)
                .series(series)
                .format(figure_format)
                .colors(colors);
            if clickable {
                chart = chart.on_click(open_label(clicks.clone(), cx));
            }
            chart.into_any_element()
        }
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
        .child(title_line(index, title, opens, switch, theme, cx))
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
