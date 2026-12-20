//! One board block: its columns of cards, shown side by side.

use blank_core::{Block, BoardColumn};
use blank_theme::ActiveTheme;
use blank_ui::{EmptyState, TextStyles};
use gpui::{
    AnyElement, Context, EventEmitter, IntoElement, Render, ScrollHandle, Window, div, prelude::*,
    px, relative,
};

/// What a person did on a board.
#[derive(Clone, PartialEq, Eq)]
pub enum BoardEvent {
    /// A card that opens a sheet was clicked or opened from the keys.
    Opened(blank_core::SheetRef),
}

/// How wide one column is when the board has room for every column at its smallest.
const MIN_COLUMN_WIDTH: f32 = 240.0;
/// How wide one column is at its widest.
const MAX_COLUMN_WIDTH: f32 = 320.0;
/// The gap between columns.
const COLUMN_GAP: f32 = 12.0;
/// The gap between cards in a column.
const CARD_GAP: f32 = 8.0;

/// One board block: its columns of cards, shown side by side.
pub struct BoardView {
    /// The board's title.
    title: String,
    /// The columns, in the block's order.
    columns: Vec<BoardColumn>,
    /// Where the board is scrolled to sideways.
    board_scroll: ScrollHandle,
    /// Where each column's body is scrolled to downwards.
    column_scrolls: Vec<ScrollHandle>,
}

impl BoardView {
    /// Makes a view showing the board block `block`. A block of another kind shows an
    /// empty board.
    pub fn new(block: Block, cx: &mut Context<Self>) -> Self {
        let mut view = Self {
            title: String::new(),
            columns: Vec::new(),
            board_scroll: ScrollHandle::new(),
            column_scrolls: Vec::new(),
        };
        view.show(block, cx);
        view
    }

    /// Shows the board block `block` in place of the one shown before.
    pub fn show(&mut self, block: Block, cx: &mut Context<Self>) {
        let (title, columns) = match block {
            Block::Board { title, columns, .. } => (title, columns),
            _ => (String::new(), Vec::new()),
        };
        self.title = title;
        self.columns = columns;
        self.column_scrolls = self.columns.iter().map(|_| ScrollHandle::new()).collect();
        cx.notify();
    }

    /// What stands above the columns.
    fn render_title(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors;
        div()
            .flex_none()
            .mb(px(12.0))
            .min_w_0()
            .truncate()
            .text_strong()
            .text_color(colors.ink)
            .child(self.title.clone())
            .into_any_element()
    }

    /// One column: its heading above its body of cards.
    fn render_column(
        &self,
        column_index: usize,
        column: &BoardColumn,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = cx.theme().colors;
        let heading = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(6.0))
            .h(px(32.0))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_strong()
                    .text_color(colors.ink)
                    .child(column.name.clone()),
            )
            .child(
                div()
                    .flex_none()
                    .text_meta()
                    .text_color(colors.ink_3)
                    .child(column.cards.len().to_string()),
            );

        let mut body = div()
            .id(("board-column-body", column_index))
            .flex()
            .flex_col()
            .gap(px(CARD_GAP))
            .flex_1()
            .min_h_0()
            .p(px(8.0))
            .rounded(px(6.0))
            .bg(colors.raised)
            .overflow_y_scroll()
            .track_scroll(&self.column_scrolls[column_index]);

        if column.cards.is_empty() {
            body = body.child(
                div()
                    .w_full()
                    .py(px(12.0))
                    .text_center()
                    .text_meta()
                    .text_color(colors.ink_3)
                    .child("Nothing here."),
            );
        } else {
            for (card_index, card) in column.cards.iter().enumerate() {
                body = body.child(self.render_card(column_index, card_index, card, cx));
            }
        }

        div()
            .flex()
            .flex_col()
            .flex_grow(1.0)
            .flex_shrink(0.0)
            .flex_basis(relative(0.0))
            .min_w(px(MIN_COLUMN_WIDTH))
            .max_w(px(MAX_COLUMN_WIDTH))
            .h_full()
            .child(heading)
            .child(body)
            .into_any_element()
    }

    /// One card: its name, then its detail and amount when they are there.
    fn render_card(
        &self,
        column_index: usize,
        card_index: usize,
        card: &blank_core::BoardCard,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = cx.theme().colors;
        let id = column_index * 1000 + card_index;
        let opens = match (&card.sheet, &card.key) {
            (Some(sheet), Some(key)) => Some(blank_core::SheetRef {
                kind: sheet.clone(),
                key: key.clone(),
            }),
            _ => None,
        };
        let mut content = div()
            .id(("board-card-hit", id))
            .flex()
            .flex_col()
            .w_full()
            .px(px(12.0))
            .py(px(10.0))
            .child(
                div()
                    .min_w_0()
                    .line_clamp(2)
                    .text_ellipsis()
                    .text_strong()
                    .text_color(colors.ink)
                    .child(card.name.clone()),
            );

        if !card.detail.is_empty() || !card.amount.is_empty() {
            let mut meta = div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .mt(px(4.0))
                .when(card.detail.is_empty(), |this| this.justify_end());
            if !card.detail.is_empty() {
                meta = meta.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_meta()
                        .text_color(colors.ink_3)
                        .child(card.detail.clone()),
                );
            }
            if !card.amount.is_empty() {
                meta = meta.child(
                    div()
                        .min_w_0()
                        .truncate()
                        .whitespace_nowrap()
                        .text_meta()
                        .text_color(colors.ink_2)
                        .child(card.amount.clone()),
                );
            }
            content = content.child(meta);
        }

        if let Some(opens) = opens {
            content = content.cursor_pointer().on_click(cx.listener(
                move |_, _: &gpui::ClickEvent, _window, cx| {
                    cx.emit(BoardEvent::Opened(opens.clone()));
                },
            ));
        }

        div()
            .id(("board-card", id))
            .flex_none()
            .w_full()
            .rounded(px(6.0))
            .border_1()
            .border_color(colors.hairline)
            .bg(colors.window)
            .when(card.sheet.is_some() && card.key.is_some(), |this| {
                this.hover(move |style| style.border_color(colors.hairline_strong))
            })
            .child(content)
            .into_any_element()
    }
}

impl EventEmitter<BoardEvent> for BoardView {}

impl Render for BoardView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut root = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .child(self.render_title(cx));

        if self.columns.is_empty() {
            return root.child(div().flex_1().min_h_0().w_full().child(EmptyState::new(
                "board-empty",
                "This board has no columns yet.",
            )));
        }

        let mut columns = div()
            .id(("board-columns", cx.entity_id()))
            .flex()
            .flex_row()
            .items_stretch()
            .gap(px(COLUMN_GAP))
            .flex_1()
            .min_h_0()
            .min_w_0()
            .w_full()
            .overflow_x_scroll()
            .track_scroll(&self.board_scroll);
        for (column_index, column) in self.columns.iter().enumerate() {
            columns = columns.child(self.render_column(column_index, column, cx));
        }
        root = root.child(columns);
        root
    }
}
