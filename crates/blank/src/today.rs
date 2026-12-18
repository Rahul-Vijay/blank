use blank_core::{ItemState, TodayItem};
use blank_theme::ActiveTheme;
use blank_ui::{Button, Mark, MarkKind, TextStyles};
use gpui::{Context, IntoElement, Render, Window, div, prelude::*, px};

/// The rows of Today.
pub struct Today {
    items: Vec<TodayItem>,
}

impl Today {
    pub fn new(items: Vec<TodayItem>) -> Self {
        Self { items }
    }

    /// Whether there is no row at all.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// How many rows still ask a person to decide.
    pub fn waiting(&self) -> usize {
        self.items.iter().filter(|item| item.asks()).count()
    }

    /// Changes only what is on screen, standing in until the database is connected.
    pub fn approve(&mut self, id: i64, cx: &mut Context<Self>) {
        if let Some(item) = self.items.iter_mut().find(|item| item.id == id) {
            if !item.asks() {
                return;
            }
            item.state = ItemState::Approved;
            item.approved = Some("just now".to_string());
            cx.notify();
        }
    }

    /// Takes an approval back. Does nothing unless the row is approved.
    pub fn undo(&mut self, id: i64, cx: &mut Context<Self>) {
        if let Some(item) = self.items.iter_mut().find(|item| item.id == id) {
            if item.state != ItemState::Approved {
                return;
            }
            item.state = ItemState::Waiting;
            item.approved = None;
            cx.notify();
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
                            .on_click(cx.listener(move |this, _, _, cx| this.approve(id, cx)))
                            .into_any_element()
                    }
                    ItemState::Approved => {
                        let id = item.id;
                        Button::new(("today-undo", index), "Undo")
                            .text()
                            .on_click(cx.listener(move |this, _, _, cx| this.undo(id, cx)))
                            .into_any_element()
                    }
                    ItemState::Held | ItemState::Failed => div().into_any_element(),
                };

                div().border_t_1().border_color(colors.hairline).child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .min_h(px(68.0))
                        .py(px(14.0))
                        .px(px(24.0))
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
                                .child(div().text_body().text_color(plan_colour).child(plan)),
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
            }))
    }
}
