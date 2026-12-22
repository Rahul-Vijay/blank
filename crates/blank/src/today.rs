use blank_core::{ItemState, Proof, SheetRef, TodayItem, keep_places};
use blank_theme::ActiveTheme;
use blank_ui::{Button, Mark, MarkKind, TextStyles};
use gpui::{
    App, Context, Div, EventEmitter, IntoElement, Render, ScrollHandle, Window, div, prelude::*,
    px, relative, transparent_black,
};

use crate::quote::quoted;

/// Which group on Today's list a row belongs to, in the order the groups show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Group {
    Waiting,
    Failed,
    Held,
    Done,
}

const GROUPS: [Group; 4] = [Group::Waiting, Group::Failed, Group::Held, Group::Done];

impl Group {
    fn of(state: ItemState) -> Self {
        match state {
            ItemState::Waiting | ItemState::NeedsLook => Group::Waiting,
            ItemState::Failed => Group::Failed,
            ItemState::Held => Group::Held,
            ItemState::Approved => Group::Done,
        }
    }
}

/// The rows of Today.
pub struct Today {
    items: Vec<TodayItem>,
    open: Option<i64>,
    /// Where the rows are scrolled to. Held here so the place is kept while another view
    /// is on screen.
    scroll: ScrollHandle,
    /// The row the keyboard is on, by its id.
    cursor: Option<i64>,
}

/// What a person did on a row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TodayEvent {
    Approved(i64),
    Undone(i64),
    /// The row's name was clicked. Carries the sheet it opens.
    Opened(SheetRef),
}

impl EventEmitter<TodayEvent> for Today {}

impl Today {
    pub fn new(items: Vec<TodayItem>) -> Self {
        Self {
            items,
            open: None,
            scroll: ScrollHandle::new(),
            cursor: None,
        }
    }

    /// Shows freshly read rows. A row already on screen keeps its place.
    pub fn set_items(&mut self, fresh: Vec<TodayItem>, cx: &mut Context<Self>) {
        self.items = keep_places(&self.items, fresh);
        if let Some(open) = self.open
            && !self
                .items
                .iter()
                .any(|item| item.id == open && item.proof.is_some())
        {
            self.open = None;
        }
        if let Some(cursor) = self.cursor
            && !self.items.iter().any(|item| item.id == cursor)
        {
            self.cursor = None;
        }
        cx.notify();
    }

    /// Whether there is no row at all.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// How many rows still ask a person to decide.
    pub fn waiting(&self) -> usize {
        self.items.iter().filter(|item| item.asks()).count()
    }

    /// Opens a row's proof, or closes it when it is already open. A row without proof stays closed.
    pub fn toggle(&mut self, id: i64, cx: &mut Context<Self>) {
        let Some(item) = self.items.iter().find(|item| item.id == id) else {
            return;
        };
        if item.proof.is_none() {
            return;
        }
        self.open = if self.open == Some(id) {
            None
        } else {
            Some(id)
        };
        cx.notify();
    }

    /// The rows grouped under their titles, in the order they show.
    fn groups(&self) -> Vec<(Group, Vec<&TodayItem>)> {
        GROUPS
            .iter()
            .filter_map(|&group| {
                let items: Vec<&TodayItem> = self
                    .items
                    .iter()
                    .filter(|item| Group::of(item.state) == group)
                    .collect();
                (!items.is_empty()).then_some((group, items))
            })
            .collect()
    }

    /// The rows in the order they show, group by group.
    fn ordered_items(&self) -> Vec<&TodayItem> {
        self.groups()
            .into_iter()
            .flat_map(|(_, items)| items)
            .collect()
    }

    /// Where the keyboard's row is among the rows in the order they show.
    fn cursor_index(&self) -> Option<usize> {
        self.cursor
            .and_then(|id| self.ordered_items().iter().position(|item| item.id == id))
    }

    /// Puts the keyboard on the row at `index`, or on the last row when there are fewer,
    /// and keeps that row in view.
    fn set_cursor(&mut self, index: usize, cx: &mut Context<Self>) {
        let items = self.ordered_items();
        if items.is_empty() {
            return;
        }
        let index = index.min(items.len() - 1);
        self.cursor = Some(items[index].id);
        self.scroll.scroll_to_item(index);
        cx.notify();
    }

    /// Moves the keyboard's row down by `by` rows, or up when `by` is negative, and keeps it
    /// in view. The first press puts it on the first row in view.
    pub fn move_cursor(&mut self, by: isize, cx: &mut Context<Self>) {
        let index = match self.cursor_index() {
            Some(index) => index.saturating_add_signed(by),
            None => self.scroll.top_item(),
        };
        self.set_cursor(index, cx);
    }

    /// Moves the keyboard's row a screenful down, or up when `down` is false. Without a
    /// row yet, it starts from the first one in view.
    pub fn move_cursor_page(&mut self, down: bool, cx: &mut Context<Self>) {
        // The rows differ in height, so a screenful is what is in view right now.
        let page = self
            .scroll
            .bottom_item()
            .saturating_sub(self.scroll.top_item())
            .max(1);
        let from = self
            .cursor_index()
            .unwrap_or_else(|| self.scroll.top_item());
        let index = if down {
            from.saturating_add(page)
        } else {
            from.saturating_sub(page)
        };
        self.set_cursor(index, cx);
    }

    /// Puts the keyboard on the first row, or with `last` on the last one.
    pub fn move_cursor_to_end(&mut self, last: bool, cx: &mut Context<Self>) {
        self.set_cursor(if last { usize::MAX } else { 0 }, cx);
    }

    /// Opens or closes the proof of the row the keyboard is on.
    pub fn toggle_cursor(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.cursor {
            self.toggle(id, cx);
        }
    }

    /// The row the keyboard is on, by its id.
    pub fn marked(&self) -> Option<i64> {
        self.cursor
    }

    /// Marks the row with `id` for the keyboard and keeps it in view. Does nothing when
    /// there is no such row.
    pub fn mark(&mut self, id: i64, cx: &mut Context<Self>) {
        if let Some(index) = self.ordered_items().iter().position(|item| item.id == id) {
            self.set_cursor(index, cx);
        }
    }

    /// Takes the keyboard off the rows.
    pub fn clear_cursor(&mut self, cx: &mut Context<Self>) {
        if self.cursor.take().is_some() {
            cx.notify();
        }
    }

    /// Approves the row. The row changes on screen at once and the decision is passed on to
    /// whoever listens.
    pub fn approve(&mut self, id: i64, cx: &mut Context<Self>) {
        if let Some(item) = self.items.iter_mut().find(|item| item.id == id) {
            if !item.asks() {
                return;
            }
            item.state = ItemState::Approved;
            item.approved = Some("just now".to_string());
            cx.notify();
            cx.emit(TodayEvent::Approved(id));
        }
    }

    /// Takes an approval back. The row changes on screen at once and the decision is passed on
    /// to whoever listens. Does nothing unless the row is approved.
    pub fn undo(&mut self, id: i64, cx: &mut Context<Self>) {
        if let Some(item) = self.items.iter_mut().find(|item| item.id == id) {
            if item.state != ItemState::Approved {
                return;
            }
            item.state = ItemState::Waiting;
            item.approved = None;
            item.refused = None;
            cx.notify();
            cx.emit(TodayEvent::Undone(id));
        }
    }

    /// Asks for the sheet of what a row is about. Does nothing when the row names none.
    pub fn open_sheet(&mut self, id: i64, cx: &mut Context<Self>) {
        if let Some(about) = self
            .items
            .iter()
            .find(|item| item.id == id)
            .and_then(|item| item.about.clone())
        {
            cx.emit(TodayEvent::Opened(about));
        }
    }
}

/// The proof of a row, with the quote, facts and lines Blank picked out.
fn proof_view(proof: &Proof, approved: bool, cx: &App) -> Div {
    let colors = cx.theme().colors;
    div()
        .flex()
        .flex_col()
        .when(!proof.source.is_empty(), |this| {
            this.child(
                div()
                    .mb(px(4.0))
                    .text_meta()
                    .text_color(colors.ink_3)
                    .child(proof.source.clone()),
            )
        })
        .when(!proof.quote.is_empty(), |this| {
            this.child(quoted(&proof.quote, cx))
        })
        .when(!proof.facts.is_empty(), |this| {
            this.child(
                div()
                    .flex()
                    .flex_wrap()
                    .mt(px(14.0))
                    .gap_x(px(28.0))
                    .gap_y(px(6.0))
                    .children(proof.facts.iter().map(|fact| {
                        div()
                            .flex()
                            .items_baseline()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_body()
                                    .text_color(colors.ink_3)
                                    .child(fact.label.clone()),
                            )
                            .child(
                                div()
                                    .text_body()
                                    .border_b_1()
                                    .border_dashed()
                                    .border_color(if approved {
                                        transparent_black()
                                    } else {
                                        colors.pencil_line
                                    })
                                    .text_color(if approved { colors.ink } else { colors.pencil })
                                    .child(fact.value.clone()),
                            )
                    })),
            )
        })
        .when(!proof.lines.is_empty(), |this| {
            this.child(
                div()
                    .flex()
                    .flex_col()
                    .children(proof.lines.iter().enumerate().map(|(line_index, line)| {
                        div()
                            .flex()
                            .items_center()
                            .h(px(28.0))
                            .gap(px(16.0))
                            .text_body()
                            .text_color(colors.ink_2)
                            .when(line_index > 0, |this| {
                                this.border_t_1().border_color(colors.hairline)
                            })
                            .child(
                                div()
                                    .flex_none()
                                    .w(relative(0.37))
                                    .truncate()
                                    .text_color(colors.ink)
                                    .child(line.name.clone()),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .child(line.detail.clone()),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .w(px(72.0))
                                    .text_right()
                                    .whitespace_nowrap()
                                    .text_color(colors.ink)
                                    .child(line.amount.clone()),
                            )
                    })),
            )
        })
        .when_some(proof.more.clone(), |this, more| {
            this.child(
                div()
                    .mt(px(8.0))
                    .text_body()
                    .text_color(colors.ink_3)
                    .child(more),
            )
        })
}

impl Render for Today {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;
        let groups = self.groups();
        let total_rows: usize = groups.iter().map(|(_, items)| items.len()).sum();
        let picked_index = self
            .cursor_index()
            .unwrap_or(0)
            .min(total_rows.saturating_sub(1));
        let wide = f32::from(window.viewport_size().width) >= 1000.0;
        let side_width = if wide { 330.0 } else { 264.0 };

        let rows = self.ordered_items();
        let side = div()
            .id("today-list")
            .flex()
            .flex_col()
            .flex_none()
            .w(px(side_width))
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .border_r_1()
            .border_color(colors.line)
            .px(px(8.0))
            .pb(px(8.0))
            .children(rows.into_iter().enumerate().map(|(index, item)| {
                let kind = match item.state {
                    ItemState::Waiting => MarkKind::Ring,
                    ItemState::NeedsLook => MarkKind::Look,
                    ItemState::Held => MarkKind::Pause,
                    ItemState::Approved => MarkKind::Check,
                    ItemState::Failed => MarkKind::Fail,
                };
                let meta = match (item.state, &item.approved) {
                    (ItemState::Approved, Some(approved)) => format!("Approved {approved}"),
                    (ItemState::Approved, None) => "Approved".to_string(),
                    _ => item.meta.clone(),
                };
                let plan = match (item.state, &item.done) {
                    (ItemState::Approved, Some(done)) => done.clone(),
                    _ => item.plan.clone(),
                };
                let plan_colour = match item.state {
                    ItemState::Waiting => colors.pencil,
                    ItemState::NeedsLook => colors.amber,
                    ItemState::Held => colors.ink_2,
                    ItemState::Approved => colors.ink,
                    ItemState::Failed => colors.red,
                };
                let slot = match item.state {
                    ItemState::Waiting | ItemState::NeedsLook => {
                        let id = item.id;
                        let label = match item.count {
                            Some(count) if count > 1 => format!("Approve {count}"),
                            _ => "Approve".to_string(),
                        };
                        Button::new(("today-approve", index), label)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.approve(id, cx);
                            }))
                            .into_any_element()
                    }
                    ItemState::Approved => {
                        let id = item.id;
                        Button::new(("today-undo", index), "Undo")
                            .text()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.undo(id, cx);
                            }))
                            .into_any_element()
                    }
                    ItemState::Held | ItemState::Failed => div().into_any_element(),
                };
                let id = item.id;
                let approved = item.state == ItemState::Approved;
                let is_open = self.open == Some(id) && item.proof.is_some();
                let is_cursor = self.cursor == Some(id);
                let drawer = if is_open {
                    item.proof.as_ref().map(|proof| {
                        div()
                            .pt(px(2.0))
                            .pr(px(140.0))
                            .pb(px(18.0))
                            .pl(px(48.0))
                            .child(proof_view(proof, approved, cx))
                    })
                } else {
                    None
                };

                div()
                    .border_t_1()
                    .border_color(colors.hairline)
                    .when(is_open, |this| this.bg(colors.raised))
                    .child(
                        div()
                            .id(("today-row", index))
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .min_h(px(68.0))
                            .py(px(14.0))
                            .px(px(24.0))
                            .when(is_cursor, |this| {
                                // The row the keyboard is on: pressed, with a line down its left edge.
                                this.bg(colors.pressed).child(
                                    div()
                                        .absolute()
                                        .top_0()
                                        .bottom_0()
                                        .left_0()
                                        .w(px(2.0))
                                        .bg(colors.ink),
                                )
                            })
                            .when(item.proof.is_some(), |this| {
                                this.cursor_pointer().on_click(
                                    cx.listener(move |this, _, _, cx| this.toggle(id, cx)),
                                )
                            })
                            .when(item.proof.is_some() && !is_cursor, |this| {
                                this.hover(move |style| style.bg(colors.raised))
                            })
                            .child(
                                div()
                                    .flex_none()
                                    .self_start()
                                    .mt(px(4.0))
                                    .child(Mark::new(kind)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .flex()
                                            .items_baseline()
                                            .gap(px(8.0))
                                            .overflow_hidden()
                                            .child(
                                                div()
                                                    .id(("today-name", index))
                                                    .flex_none()
                                                    .whitespace_nowrap()
                                                    .text_strong()
                                                    .text_color(colors.ink)
                                                    .when(item.about.is_some(), |this| {
                                                        this.cursor_pointer()
                                                            .hover(|style| style.underline())
                                                            .on_click(cx.listener(
                                                                move |this, _, _, cx| {
                                                                    cx.stop_propagation();
                                                                    this.open_sheet(id, cx);
                                                                },
                                                            ))
                                                    })
                                                    .child(item.name.clone()),
                                            )
                                            .child(
                                                div()
                                                    .min_w_0()
                                                    .truncate()
                                                    .text_meta()
                                                    .text_color(colors.ink_3)
                                                    .child(meta),
                                            ),
                                    )
                                    .child(div().text_body().text_color(plan_colour).child(plan))
                                    .when_some(item.refused.clone(), |this, refused| {
                                        this.child(
                                            div()
                                                .mt(px(2.0))
                                                .text_meta()
                                                .text_color(colors.red)
                                                .child(refused),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .w(px(96.0))
                                    .text_right()
                                    .whitespace_nowrap()
                                    .text_strong()
                                    .text_color(colors.ink)
                                    .child(item.amount.clone().unwrap_or_default()),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_none()
                                    .w(px(104.0))
                                    .justify_end()
                                    .items_center()
                                    .child(slot),
                            ),
                    )
                    .when_some(drawer, |this, drawer| this.child(drawer))
            }));

        let picked = groups
            .iter()
            .flat_map(|(_, items)| items.iter().copied())
            .nth(picked_index);
        let Some(picked) = picked else {
            return div().flex().flex_1().min_h_0().child(side);
        };
        let picked_id = picked.id;
        let mut title = div()
            .id(("today-title", picked_index))
            .text_title()
            .text_color(colors.ink);
        if picked.about.is_some() {
            title = title
                .cursor_pointer()
                .hover(|style| style.underline())
                .on_click(cx.listener(move |this, _, _, cx| this.open_sheet(picked_id, cx)));
        }
        let title = title.child(picked.name.clone());

        let (plan_text, plan_color) = match picked.state {
            ItemState::Waiting | ItemState::NeedsLook => (picked.plan.clone(), colors.wait),
            ItemState::Approved => (
                picked.done.clone().unwrap_or_else(|| picked.plan.clone()),
                colors.ink,
            ),
            ItemState::Failed => (picked.plan.clone(), colors.bad),
            ItemState::Held => (picked.plan.clone(), colors.soft_on),
        };
        let plan = div()
            .mt(px(3.0))
            .text_plan()
            .text_color(plan_color)
            .child(plan_text);

        let content = div().flex().flex_col().child(title).child(plan).when_some(
            picked.refused.clone(),
            |this, refused| {
                this.child(
                    div()
                        .mt(px(2.0))
                        .text_meta()
                        .text_color(colors.bad)
                        .child(refused),
                )
            },
        );

        let pane = div()
            .id("today-pane")
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_y_scroll()
            .px(px(26.0))
            .py(px(20.0))
            .child(content);

        div()
            .flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(side)
            .child(pane)
    }
}
