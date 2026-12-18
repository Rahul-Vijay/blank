use blank_core::{ItemState, TodayItem, keep_places};
use blank_theme::ActiveTheme;
use blank_ui::{Button, Mark, MarkKind, TextStyles};
use gpui::{
    Context, EventEmitter, HighlightStyle, IntoElement, Render, ScrollHandle, StyledText,
    UnderlineStyle, Window, div, prelude::*, px, relative, transparent_black,
};

/// The rows of Today.
pub struct Today {
    items: Vec<TodayItem>,
    open: Option<i64>,
    /// Where the rows are scrolled to. Held here so the place is kept while another view
    /// is on screen.
    scroll: ScrollHandle,
}

/// What a person decided on a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TodayEvent {
    Approved(i64),
    Undone(i64),
}

impl EventEmitter<TodayEvent> for Today {}

impl Today {
    pub fn new(items: Vec<TodayItem>) -> Self {
        Self {
            items,
            open: None,
            scroll: ScrollHandle::new(),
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
}

impl Render for Today {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;

        div()
            .id("today-rows")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .children(self.items.iter().enumerate().map(|(index, item)| {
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
                let drawer = if is_open {
                    item.proof.as_ref().map(|proof| {
                        let mut quote_text = String::new();
                        let mut highlights = Vec::new();
                        for piece in &proof.quote {
                            let start = quote_text.len();
                            quote_text.push_str(&piece.text);
                            if piece.marked {
                                highlights.push((
                                    start..quote_text.len(),
                                    HighlightStyle {
                                        color: Some(colors.ink),
                                        underline: Some(UnderlineStyle {
                                            thickness: px(1.0),
                                            color: Some(colors.pencil),
                                            wavy: false,
                                        }),
                                        ..Default::default()
                                    },
                                ));
                            }
                        }

                        div()
                            .pt(px(2.0))
                            .pr(px(140.0))
                            .pb(px(18.0))
                            .pl(px(48.0))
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
                                this.child(
                                    div()
                                        .max_w(px(480.0))
                                        .pl(px(12.0))
                                        .border_l_2()
                                        .border_color(colors.hairline_strong)
                                        .text_body()
                                        .text_color(colors.ink_2)
                                        .child(
                                            StyledText::new(quote_text).with_highlights(highlights),
                                        ),
                                )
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
                                                        .text_color(if approved {
                                                            colors.ink
                                                        } else {
                                                            colors.pencil
                                                        })
                                                        .child(fact.value.clone()),
                                                )
                                        })),
                                )
                            })
                            .when(!proof.lines.is_empty(), |this| {
                                this.child(div().flex().flex_col().children(
                                    proof.lines.iter().enumerate().map(|(line_index, line)| {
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
                                    }),
                                ))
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
                            .when(item.proof.is_some(), |this| {
                                this.cursor_pointer()
                                    .hover(move |style| style.bg(colors.raised))
                                    .on_click(
                                        cx.listener(move |this, _, _, cx| this.toggle(id, cx)),
                                    )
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
                                                    .flex_none()
                                                    .whitespace_nowrap()
                                                    .text_strong()
                                                    .text_color(colors.ink)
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
                                                .child(format!(
                                                    "This could not be undone, so it stays as it is. The reason: {refused}"
                                                )),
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
            }))
    }
}
