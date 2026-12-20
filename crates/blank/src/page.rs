//! One page of blocks: its figures, charts, short lists and boards.

use blank_core::{Block, ChartSeries as CoreChartSeries, ChartShape, Open, Page, Tone};
use blank_theme::{ActiveTheme, ThemeColors};
use blank_ui::{
    BarChart, Button, ChartSeries, EmptyState, LineChart, NumberTile, ProgressBar, ShareChart,
    TextStyles, TileTone, WorkingRing, WorkingRingSize,
};
use gpui::{
    AnyElement, Context, Div, EventEmitter, IntoElement, Pixels, Render, ScrollHandle, Window, div,
    point, prelude::*, px, relative,
};

use crate::actions::OpenRow;

/// The space between two rows and between two blocks of a row.
const GAP: f32 = 16.0;
/// The space above the first row of a page.
const TOP: f32 = 8.0;
/// The space at each side of a page.
const SIDE: f32 = 24.0;
/// The space under the last row of a page.
const BOTTOM: f32 = 24.0;
/// The height of a chart, a board or a calendar block, frame included.
const TALL_BLOCK_HEIGHT: f32 = 280.0;
/// The narrowest a block of a page may be.
const MIN_BLOCK_WIDTH: f32 = 240.0;
/// How far the Up and Down keys scroll a page.
const SCROLL_STEP: f32 = 40.0;

/// How many blocks of a row fit side by side in `available` pixels without any being
/// narrower than [`MIN_BLOCK_WIDTH`].
fn blocks_per_line(available: f32, count: usize) -> usize {
    let fit = ((available + GAP) / (MIN_BLOCK_WIDTH + GAP)).floor() as usize;
    fit.clamp(1, count.max(1))
}

/// What the open page holds right now.
enum State {
    /// The page has not been read yet.
    Reading,
    /// The page was read and holds these blocks.
    Shown(Page),
    /// The page is no longer there or could not be read.
    Unavailable,
}

/// What a page tells the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PageEvent {
    /// Something on the page was clicked: a list, a sheet or a process to open.
    Opened(Open),
}

/// One page of a workspace, drawn under its title.
pub struct PageView {
    state: State,
    /// Where the page is scrolled to. Held here so the place is kept while the page is
    /// read again.
    scroll: ScrollHandle,
}

impl EventEmitter<PageEvent> for PageView {}

impl PageView {
    /// A page that shows nothing yet, being read for the first time.
    pub fn new() -> Self {
        Self {
            state: State::Reading,
            scroll: ScrollHandle::new(),
        }
    }

    /// Shows what was read. A page already on screen keeps its place.
    pub fn show(&mut self, page: Page, cx: &mut Context<Self>) {
        self.state = State::Shown(page);
        cx.notify();
    }

    /// Says there is no such page.
    pub fn miss(&mut self, cx: &mut Context<Self>) {
        self.state = State::Unavailable;
        cx.notify();
    }

    /// Says the page could not be read.
    pub fn fail(&mut self, cx: &mut Context<Self>) {
        self.state = State::Unavailable;
        cx.notify();
    }

    /// Shows nothing while another page is opened.
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.state = State::Reading;
        self.scroll = ScrollHandle::new();
        cx.notify();
    }

    /// Scrolls the page by `steps` presses of Up (negative) or Down (positive).
    pub fn scroll_step(&mut self, steps: isize, cx: &mut Context<Self>) {
        let by = steps as f32 * SCROLL_STEP;
        let y = self.scroll.offset().y - px(by);
        self.set_scroll_y(y, cx);
    }

    /// Scrolls the page a screenful down, or up when `down` is false, keeping 40 in view.
    pub fn scroll_page(&mut self, down: bool, cx: &mut Context<Self>) {
        let height = f32::from(self.scroll.bounds().size.height);
        let by = (height - SCROLL_STEP).max(0.0);
        let delta = if down { px(by) } else { px(-by) };
        let y = self.scroll.offset().y - delta;
        self.set_scroll_y(y, cx);
    }

    /// Scrolls the page to its top, or with `last` to its bottom.
    pub fn scroll_to_end(&mut self, last: bool, cx: &mut Context<Self>) {
        let y = if last {
            -self.scroll.max_offset().y
        } else {
            px(0.0)
        };
        self.set_scroll_y(y, cx);
    }

    /// Puts the scroll at `y`, kept between the top and the bottom of the page.
    fn set_scroll_y(&mut self, y: Pixels, cx: &mut Context<Self>) {
        let top = -self.scroll.max_offset().y;
        let y = y.max(top).min(px(0.0));
        self.scroll.set_offset(point(px(0.0), y));
        cx.notify();
    }
}

impl Default for PageView {
    fn default() -> Self {
        Self::new()
    }
}

/// The box every kind of block draws its contents in, except the number tile, which
/// draws its own.
fn frame(colors: ThemeColors, content: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .p(px(16.0))
        .border_1()
        .border_color(colors.hairline)
        .rounded(px(6.0))
        .bg(colors.window)
        .child(content)
}

/// A chart block, drawn as bars, a line or a share of a whole.
fn chart_block(
    shape: ChartShape,
    title: String,
    labels: Vec<String>,
    core_series: &[CoreChartSeries],
    colors: ThemeColors,
) -> AnyElement {
    let series: Vec<ChartSeries> = core_series
        .iter()
        .map(|series| {
            let values: Vec<f64> = series
                .values
                .iter()
                .map(|value| value.as_f64().unwrap_or(0.0))
                .collect();
            let chart = ChartSeries::new(series.name.clone(), values);
            if series.shown.len() == series.values.len() && !series.shown.is_empty() {
                chart.shown_texts(series.shown.clone())
            } else {
                chart
            }
        })
        .collect();
    let chart: AnyElement = match shape {
        ChartShape::Bar => BarChart::new(title)
            .labels(labels)
            .series(series)
            .into_any_element(),
        ChartShape::Line => LineChart::new(title)
            .labels(labels)
            .series(series)
            .into_any_element(),
        ChartShape::Share => ShareChart::new(title)
            .labels(labels)
            .series(series)
            .into_any_element(),
    };
    let room = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .w_full()
        .child(chart);
    frame(colors, room)
        .h(px(TALL_BLOCK_HEIGHT))
        .into_any_element()
}

/// One block, as wide as the others of its row and as tall as the tallest of them.
fn block_cell(
    block: &Block,
    index: usize,
    colors: ThemeColors,
    cx: &mut Context<PageView>,
) -> AnyElement {
    match block {
        Block::Number {
            label,
            value,
            note,
            tone,
            opens,
        } => {
            let mut tile = NumberTile::new(("page-number", index), label.clone(), value.clone());
            if let Some(note) = note {
                tile = tile.note(note.clone());
            }
            if let Some(tone) = tone {
                tile = tile.tone(match tone {
                    Tone::Good => TileTone::Good,
                    Tone::Bad => TileTone::Bad,
                });
            }
            let cell = div().flex().flex_row().items_stretch().flex_1().min_w_0();
            match opens {
                Some(open) => {
                    let pointer_open = open.clone();
                    let enter_open = open.clone();
                    let tile = tile.on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(PageEvent::Opened(pointer_open.clone()))
                    }));
                    cell.id(("page-number-open", index))
                        .on_action(cx.listener(move |_, _: &OpenRow, _, cx| {
                            cx.emit(PageEvent::Opened(enter_open.clone()))
                        }))
                        .child(tile)
                        .into_any_element()
                }
                None => cell.child(tile).into_any_element(),
            }
        }
        Block::Progress {
            label,
            done,
            of,
            note,
        } => {
            let mut bar = ProgressBar::new(
                label.clone(),
                done.as_f64().unwrap_or(0.0),
                of.as_f64().unwrap_or(0.0),
            );
            if let Some(note) = note {
                bar = bar.note(note.clone());
            }
            frame(colors, bar).into_any_element()
        }
        Block::Chart {
            shape,
            title,
            labels,
            series,
            ..
        } => chart_block(*shape, title.clone(), labels.clone(), series, colors),
        Block::Rows { title, rows, opens } => {
            let mut heading = div()
                .id(("page-rows-heading", index))
                .flex()
                .items_baseline()
                .gap(px(6.0))
                .w_full()
                .child(
                    div()
                        .text_strong()
                        .text_color(colors.ink)
                        .child(title.clone()),
                )
                .child(
                    div()
                        .text_meta()
                        .text_color(colors.ink_3)
                        .child(rows.len().to_string()),
                );
            if let Some(open) = opens {
                let pointer_open = open.clone();
                let enter_open = open.clone();
                heading = heading
                    .focusable()
                    .tab_stop(true)
                    .cursor_pointer()
                    .hover(move |style| style.bg(colors.raised))
                    .focus(move |style| style.bg(colors.raised))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(PageEvent::Opened(pointer_open.clone()))
                    }))
                    .on_action(cx.listener(move |_, _: &OpenRow, _, cx| {
                        cx.emit(PageEvent::Opened(enter_open.clone()))
                    }));
            }
            let mut content = div().flex().flex_col().w_full().min_w_0().child(heading);
            if rows.is_empty() {
                content = content.child(
                    div()
                        .mt(px(8.0))
                        .text_body()
                        .text_color(colors.ink_3)
                        .child("Nothing here."),
                );
            } else {
                let mut list = div().flex().flex_col().w_full().min_w_0().mt(px(8.0));
                for (row_number, row) in rows.iter().enumerate() {
                    let open = match (&row.sheet, &row.key) {
                        (Some(sheet), Some(key)) => Some(Open::Sheet {
                            sheet: sheet.clone(),
                            key: key.clone(),
                        }),
                        _ => None,
                    };
                    let mut line = div()
                        .id(("page-rows-row", index * 1000 + row_number))
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(px(16.0))
                        .h(px(40.0))
                        .border_t_1()
                        .border_color(colors.hairline)
                        .text_body()
                        .text_color(colors.ink_2)
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .flex_grow(1.2)
                                .flex_shrink(1.0)
                                .flex_basis(relative(0.0))
                                .min_w(px(120.0))
                                .text_strong()
                                .text_color(colors.ink)
                                .child(row.name.clone()),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .flex_grow(2.4)
                                .flex_shrink(1.0)
                                .flex_basis(relative(0.0))
                                .child(row.detail.clone()),
                        )
                        .child(
                            div()
                                .flex_none()
                                .w(px(88.0))
                                .truncate()
                                .text_right()
                                .text_color(colors.ink)
                                .child(row.amount.clone()),
                        );
                    if let Some(open) = open {
                        let pointer_open = open.clone();
                        let enter_open = open.clone();
                        line = line
                            .focusable()
                            .tab_stop(true)
                            .cursor_pointer()
                            .hover(move |style| style.bg(colors.raised))
                            .focus(move |style| style.bg(colors.raised))
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.emit(PageEvent::Opened(pointer_open.clone()))
                            }))
                            .on_action(cx.listener(move |_, _: &OpenRow, _, cx| {
                                cx.emit(PageEvent::Opened(enter_open.clone()))
                            }));
                    }
                    list = list.child(line);
                }
                content = content.child(list);
            }
            frame(colors, content).into_any_element()
        }
        Block::Text { heading, body } => {
            let mut content = div().flex().flex_col().w_full().min_w_0();
            if let Some(heading) = heading {
                content = content.child(
                    div()
                        .text_strong()
                        .text_color(colors.ink)
                        .child(heading.clone()),
                );
            }
            if let Some(body) = body {
                content = content.child(
                    div()
                        .when(heading.is_some(), |this| this.mt(px(4.0)))
                        .text_body()
                        .text_color(colors.ink_2)
                        .child(body.clone()),
                );
            }
            frame(colors, content).into_any_element()
        }
        Block::Board { .. } => frame(colors, crate::board::board_block(block, cx))
            .h(px(TALL_BLOCK_HEIGHT))
            .into_any_element(),
        Block::Calendar { .. } => frame(colors, crate::calendar::calendar_block(block, cx))
            .h(px(TALL_BLOCK_HEIGHT))
            .into_any_element(),
        Block::Action { label, .. } => {
            let button = Button::new(("page-action", index), label.clone()).disabled(true);
            frame(
                colors,
                div().flex().flex_row().w_full().min_w_0().child(button),
            )
            .into_any_element()
        }
    }
}

impl Render for PageView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = div()
            .id("page-view")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll);
        let colors = cx.theme().colors;
        match &self.state {
            State::Reading => root.child(
                div()
                    .flex()
                    .gap(px(12.0))
                    .pt(px(14.0))
                    .pr(px(140.0))
                    .pb(px(18.0))
                    .pl(px(24.0))
                    .border_t_1()
                    .border_color(colors.hairline)
                    .child(
                        div()
                            .flex_none()
                            .mt(px(4.0))
                            .child(WorkingRing::new(WorkingRingSize::Small)),
                    )
                    .child(
                        div()
                            .text_body()
                            .text_color(colors.ink_3)
                            .child("Opening the page."),
                    ),
            ),
            State::Unavailable => root.child(
                div()
                    .pt(px(14.0))
                    .px(px(24.0))
                    .pb(px(18.0))
                    .border_t_1()
                    .border_color(colors.hairline)
                    .text_body()
                    .text_color(colors.ink_3)
                    .child("This page could not be shown."),
            ),
            State::Shown(page) => {
                if page.rows.is_empty() {
                    return root.child(
                        EmptyState::new("page-empty", "This page is empty.")
                            .hint("Ask below for what you want to see here."),
                    );
                }
                let available = (f32::from(window.viewport_size().width) - 2.0 * SIDE).max(0.0);
                let mut rows = Vec::new();
                let mut index = 0usize;
                for row in &page.rows {
                    let per_line = blocks_per_line(available, row.len());
                    let mut lines = Vec::new();
                    for chunk in row.chunks(per_line) {
                        let mut line = div().flex().flex_row().items_stretch().gap(px(GAP));
                        for block in chunk {
                            line = line.child(block_cell(block, index, colors, cx));
                            index += 1;
                        }
                        lines.push(line);
                    }
                    rows.push(div().flex().flex_col().gap(px(GAP)).children(lines));
                }
                root.child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_none()
                        .pt(px(TOP))
                        .px(px(SIDE))
                        .pb(px(BOTTOM))
                        .gap(px(GAP))
                        .children(rows),
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::blocks_per_line;

    /// A row wraps onto more lines when a block would be narrower than 240.
    #[test]
    fn a_row_wraps_when_its_blocks_would_be_narrow() {
        assert_eq!(blocks_per_line(1440.0 - 48.0, 4), 4);
        assert_eq!(blocks_per_line(640.0 - 48.0, 4), 2);
        assert_eq!(blocks_per_line(640.0 - 48.0, 3), 2);
        assert_eq!(blocks_per_line(512.0, 2), 2);
        assert_eq!(blocks_per_line(495.0, 2), 1);
    }
}
