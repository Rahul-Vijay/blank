//! One board block: its columns of cards, shown side by side.

use blank_core::{Block, BoardCard, BoardColumn, SheetRef};
use blank_theme::ActiveTheme;
use blank_ui::{EmptyState, TextStyles};
use gpui::{
    AnyElement, App, ClickEvent, Context, EventEmitter, FocusHandle, Focusable, IntoElement,
    KeyBinding, Render, ScrollHandle, Window, actions, div, prelude::*, px, relative,
};

actions!(
    board_view,
    [
        MoveDown,
        MoveUp,
        MoveLeft,
        MoveRight,
        MoveToFirst,
        MoveToLast,
        Open
    ]
);

/// What a person did on a board.
#[derive(Clone, PartialEq, Eq)]
pub enum BoardEvent {
    /// A card that opens a sheet was clicked or opened from the keys.
    Opened(SheetRef),
}

/// How wide one column is when the board has room for every column at its smallest.
const MIN_COLUMN_WIDTH: f32 = 240.0;
/// How wide one column is at its widest.
const MAX_COLUMN_WIDTH: f32 = 320.0;
/// The gap between columns.
const COLUMN_GAP: f32 = 12.0;
/// The gap between cards in a column.
const CARD_GAP: f32 = 8.0;

/// Where the keys are on the board: which column and how far down it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Spot {
    /// The column's place in the board's order.
    column: usize,
    /// The card's place in the column.
    card: usize,
}

/// The spot the keys start on when they are on no card: the first card of the first column
/// that has cards.
fn first_spot(columns: &[BoardColumn]) -> Option<Spot> {
    let column = columns.iter().position(|column| !column.cards.is_empty())?;
    Some(Spot { column, card: 0 })
}

/// `spot` brought onto a card that is there: its own card, or the column's last card
/// when the column has fewer now. `None` when the column has gone or has no cards.
fn clamp_spot(columns: &[BoardColumn], spot: Spot) -> Option<Spot> {
    let column = columns.get(spot.column)?;
    if column.cards.is_empty() {
        return None;
    }
    Some(Spot {
        column: spot.column,
        card: spot.card.min(column.cards.len() - 1),
    })
}

/// The spot Down goes to: the next card down, stopping at the column's last card.
fn step_down(columns: &[BoardColumn], cursor: Option<Spot>) -> Option<Spot> {
    let Some(spot) = cursor.and_then(|spot| clamp_spot(columns, spot)) else {
        return first_spot(columns);
    };
    let last = columns[spot.column].cards.len() - 1;
    Some(Spot {
        column: spot.column,
        card: (spot.card + 1).min(last),
    })
}

/// The spot Up goes to: the card before, stopping at the column's first card.
fn step_up(columns: &[BoardColumn], cursor: Option<Spot>) -> Option<Spot> {
    let Some(spot) = cursor.and_then(|spot| clamp_spot(columns, spot)) else {
        return first_spot(columns);
    };
    Some(Spot {
        column: spot.column,
        card: spot.card.saturating_sub(1),
    })
}

/// The spot Home goes to: the first card of the column.
fn step_first(columns: &[BoardColumn], cursor: Option<Spot>) -> Option<Spot> {
    let Some(spot) = cursor.and_then(|spot| clamp_spot(columns, spot)) else {
        return first_spot(columns);
    };
    Some(Spot {
        column: spot.column,
        card: 0,
    })
}

/// The spot End goes to: the last card of the column.
fn step_last(columns: &[BoardColumn], cursor: Option<Spot>) -> Option<Spot> {
    let Some(spot) = cursor.and_then(|spot| clamp_spot(columns, spot)) else {
        return first_spot(columns);
    };
    Some(Spot {
        column: spot.column,
        card: columns[spot.column].cards.len() - 1,
    })
}

/// The spot Left or Right goes to: the nearest column that way that has cards, onto the
/// card at the same place or its last card when it has fewer, stopping at the ends.
fn step_sideways(columns: &[BoardColumn], cursor: Option<Spot>, right: bool) -> Option<Spot> {
    let Some(spot) = cursor.and_then(|spot| clamp_spot(columns, spot)) else {
        return first_spot(columns);
    };
    let mut column = spot.column;
    loop {
        if right {
            if column + 1 >= columns.len() {
                return Some(spot);
            }
            column += 1;
        } else {
            if column == 0 {
                return Some(spot);
            }
            column -= 1;
        }
        let cards = columns[column].cards.len();
        if cards > 0 {
            return Some(Spot {
                column,
                card: spot.card.min(cards - 1),
            });
        }
    }
}

/// One board block: its columns of cards, shown side by side.
pub struct BoardView {
    /// The keyboard's handle on the board.
    focus_handle: FocusHandle,
    /// The board's title.
    title: String,
    /// The columns, in the block's order.
    columns: Vec<BoardColumn>,
    /// The card the keys are on.
    cursor: Option<Spot>,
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
            focus_handle: cx.focus_handle().tab_stop(true),
            title: String::new(),
            columns: Vec::new(),
            cursor: None,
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
        self.cursor = None;
        self.column_scrolls = self.columns.iter().map(|_| ScrollHandle::new()).collect();
        cx.notify();
    }

    /// The card at `spot`, when there is one.
    fn card_at(&self, spot: Spot) -> Option<&BoardCard> {
        self.columns.get(spot.column)?.cards.get(spot.card)
    }

    /// Scrolls the board sideways and the card's column down so that the card is in view.
    fn scroll_cursor(&self, spot: Spot) {
        self.board_scroll.scroll_to_item(spot.column);
        if let Some(handle) = self.column_scrolls.get(spot.column) {
            handle.scroll_to_item(spot.card);
        }
    }

    /// Puts the keys on `next`, scrolls it into view and draws the board again.
    fn set_cursor(&mut self, next: Option<Spot>, cx: &mut Context<Self>) {
        if next == self.cursor {
            return;
        }
        self.cursor = next;
        if let Some(spot) = next {
            self.scroll_cursor(spot);
        }
        cx.notify();
    }

    /// Takes a click on a card: the board takes the keyboard and the keys go on that card.
    fn click_card(&mut self, spot: Spot, opens: Option<SheetRef>, cx: &mut Context<Self>) {
        if self.card_at(spot).is_none() {
            return;
        }
        self.cursor = Some(spot);
        cx.notify();
        if let Some(opens) = opens {
            cx.emit(BoardEvent::Opened(opens));
        }
    }

    /// Opens the sheet of the card the keys are on, when it opens one.
    fn open_cursor(&mut self, cx: &mut Context<Self>) {
        let Some(spot) = self.cursor else {
            return;
        };
        let Some(card) = self.card_at(spot) else {
            return;
        };
        if let (Some(sheet), Some(key)) = (&card.sheet, &card.key) {
            cx.emit(BoardEvent::Opened(SheetRef {
                kind: sheet.clone(),
                key: key.clone(),
            }));
        }
    }

    /// Moves the keys down a card.
    fn on_move_down(&mut self, _: &MoveDown, _window: &mut Window, cx: &mut Context<Self>) {
        let next = step_down(&self.columns, self.cursor);
        self.set_cursor(next, cx);
    }

    /// Moves the keys up a card.
    fn on_move_up(&mut self, _: &MoveUp, _window: &mut Window, cx: &mut Context<Self>) {
        let next = step_up(&self.columns, self.cursor);
        self.set_cursor(next, cx);
    }

    /// Moves the keys to the column on the left that has cards.
    fn on_move_left(&mut self, _: &MoveLeft, _window: &mut Window, cx: &mut Context<Self>) {
        let next = step_sideways(&self.columns, self.cursor, false);
        self.set_cursor(next, cx);
    }

    /// Moves the keys to the column on the right that has cards.
    fn on_move_right(&mut self, _: &MoveRight, _window: &mut Window, cx: &mut Context<Self>) {
        let next = step_sideways(&self.columns, self.cursor, true);
        self.set_cursor(next, cx);
    }

    /// Moves the keys to the column's first card.
    fn on_move_to_first(&mut self, _: &MoveToFirst, _window: &mut Window, cx: &mut Context<Self>) {
        let next = step_first(&self.columns, self.cursor);
        self.set_cursor(next, cx);
    }

    /// Moves the keys to the column's last card.
    fn on_move_to_last(&mut self, _: &MoveToLast, _window: &mut Window, cx: &mut Context<Self>) {
        let next = step_last(&self.columns, self.cursor);
        self.set_cursor(next, cx);
    }

    /// Opens the sheet of the card the keys are on.
    fn on_open(&mut self, _: &Open, _window: &mut Window, cx: &mut Context<Self>) {
        self.open_cursor(cx);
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
        card: &BoardCard,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = cx.theme().colors;
        let id = column_index * 1000 + card_index;
        let spot = Spot {
            column: column_index,
            card: card_index,
        };
        let is_cursor = self.cursor == Some(spot);
        let opens = match (&card.sheet, &card.key) {
            (Some(sheet), Some(key)) => Some(SheetRef {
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

        let click_opens = opens.clone();
        content = content.on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            window.focus(&this.focus_handle, cx);
            this.click_card(spot, click_opens.clone(), cx);
        }));
        if opens.is_some() {
            content = content.cursor_pointer();
        }

        div()
            .id(("board-card", id))
            .flex_none()
            .w_full()
            .rounded(px(6.0))
            .border_1()
            .border_color(colors.hairline)
            .bg(if is_cursor {
                colors.pressed
            } else {
                colors.window
            })
            .when(opens.is_some(), |this| {
                this.hover(move |style| style.border_color(colors.hairline_strong))
            })
            .child(content)
            .into_any_element()
    }
}

impl EventEmitter<BoardEvent> for BoardView {}

/// Registers the board's key bindings (key context "Board"). Call once at start-up.
pub fn bind_board_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("down", MoveDown, Some("Board")),
        KeyBinding::new("up", MoveUp, Some("Board")),
        KeyBinding::new("left", MoveLeft, Some("Board")),
        KeyBinding::new("right", MoveRight, Some("Board")),
        KeyBinding::new("home", MoveToFirst, Some("Board")),
        KeyBinding::new("end", MoveToLast, Some("Board")),
        KeyBinding::new("enter", Open, Some("Board")),
    ]);
}

impl Focusable for BoardView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for BoardView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut root = div()
            .id(("board-view", cx.entity_id()))
            .track_focus(&self.focus_handle)
            .key_context("Board")
            .on_action(cx.listener(Self::on_move_down))
            .on_action(cx.listener(Self::on_move_up))
            .on_action(cx.listener(Self::on_move_left))
            .on_action(cx.listener(Self::on_move_right))
            .on_action(cx.listener(Self::on_move_to_first))
            .on_action(cx.listener(Self::on_move_to_last))
            .on_action(cx.listener(Self::on_open))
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
