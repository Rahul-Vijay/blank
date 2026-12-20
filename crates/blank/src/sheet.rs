use blank_core::{FieldKind, Sheet, SheetRef};
use blank_theme::ActiveTheme;
use blank_ui::{BackLink, Mark, MarkKind, TextStyles};
use gpui::{
    Context, EventEmitter, FocusHandle, IntoElement, Render, ScrollHandle, SharedString, Window,
    div, prelude::*, px, relative, transparent_black,
};

use crate::quote::quoted;

/// What a sheet tells the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SheetEvent {
    /// The back link was clicked.
    Back,
    /// Something that opens another sheet was clicked.
    Opened(SheetRef),
}

enum State {
    /// Nothing has been read yet.
    Reading,
    Shown(Box<Sheet>),
    /// There is no such thing.
    Missing,
    /// It could not be read. The text says why.
    Failed(String),
}

/// The focus stops of one editable field: its value and the quiet word beside it.
struct FieldHandles {
    value: FocusHandle,
    action: FocusHandle,
}

/// One thing's sheet: its details, what it is linked to and the words captured about it.
pub struct SheetView {
    /// The name of the place the back link returns to.
    back: SharedString,
    state: State,
    scroll: ScrollHandle,
    /// The focus stops of each field.
    field_handles: Vec<FieldHandles>,
}

impl EventEmitter<SheetEvent> for SheetView {}

impl SheetView {
    /// A sheet that shows nothing yet. Its back link names `back`.
    pub fn new(back: impl Into<SharedString>) -> Self {
        Self {
            back: back.into(),
            state: State::Reading,
            scroll: ScrollHandle::new(),
            field_handles: Vec::new(),
        }
    }

    /// Shows what was read.
    pub fn show(&mut self, sheet: Sheet, cx: &mut Context<Self>) {
        while self.field_handles.len() < sheet.fields.len() {
            self.field_handles.push(FieldHandles {
                value: cx.focus_handle().tab_stop(true),
                action: cx.focus_handle().tab_stop(true),
            });
        }
        self.field_handles.truncate(sheet.fields.len());
        self.state = State::Shown(Box::new(sheet));
        cx.notify();
    }

    /// Says there is no such thing.
    pub fn miss(&mut self, cx: &mut Context<Self>) {
        self.state = State::Missing;
        cx.notify();
    }

    /// Says why the sheet could not be read.
    pub fn fail(&mut self, reason: impl Into<String>, cx: &mut Context<Self>) {
        self.state = State::Failed(reason.into());
        cx.notify();
    }

    /// What it shows, once something was read.
    pub fn shown(&self) -> Option<&Sheet> {
        match &self.state {
            State::Shown(sheet) => Some(sheet.as_ref()),
            _ => None,
        }
    }
}

impl Render for SheetView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;

        let back = div().flex().flex_none().pt(px(16.0)).px(px(24.0)).child(
            BackLink::new("sheet-back", self.back.clone())
                .on_click(cx.listener(|_, _, _, cx| cx.emit(SheetEvent::Back))),
        );
        let root = div().flex().flex_col().flex_1().min_h_0().child(back);

        match &self.state {
            State::Reading => root,
            State::Missing => root.child(
                div()
                    .mt(px(16.0))
                    .pt(px(14.0))
                    .px(px(24.0))
                    .pb(px(18.0))
                    .border_t_1()
                    .border_color(colors.hairline)
                    .text_body()
                    .text_color(colors.ink_3)
                    .child("There is nothing to show here. It may have been removed."),
            ),
            State::Failed(reason) => root.child(
                div()
                    .flex()
                    .gap(px(12.0))
                    .mt(px(16.0))
                    .pt(px(14.0))
                    .px(px(24.0))
                    .pb(px(18.0))
                    .border_t_1()
                    .border_color(colors.hairline)
                    .child(
                        div()
                            .flex_none()
                            .mt(px(4.0))
                            .child(Mark::new(MarkKind::Fail)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .child(
                                div()
                                    .text_body()
                                    .text_color(colors.red)
                                    .child("Blank could not read this sheet. Nothing was changed."),
                            )
                            .child(
                                div()
                                    .mt(px(2.0))
                                    .text_meta()
                                    .text_color(colors.ink_3)
                                    .child(reason.clone()),
                            ),
                    ),
            ),
            State::Shown(sheet) => {
                let sheet = sheet.as_ref();
                let mut head = div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .pt(px(6.0))
                    .px(px(24.0))
                    .pb(px(16.0))
                    .child(
                        div()
                            .text_title()
                            .text_color(colors.ink)
                            .truncate()
                            .child(sheet.title.clone()),
                    );
                if !sheet.sub.is_empty() {
                    head = head.child(
                        div()
                            .mt(px(2.0))
                            .text_body()
                            .text_color(colors.ink_2)
                            .child(sheet.sub.clone()),
                    );
                }

                let mut body = div()
                    .id("sheet-body")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll);

                if !sheet.fields.is_empty() {
                    let mut block = div()
                        .flex_none()
                        .flex()
                        .flex_col()
                        .pt(px(8.0))
                        .px(px(24.0))
                        .pb(px(12.0))
                        .border_t_1()
                        .border_color(colors.hairline);
                    for (line_index, line) in sheet.fields.chunks(2).enumerate() {
                        let line_group: SharedString =
                            format!("sheet-field-line-{}", line_index).into();
                        let mut field_line = div()
                            .id(("sheet-field-line", line_index))
                            .group(line_group.clone())
                            .flex()
                            .gap(px(48.0));
                        for (offset, field) in line.iter().enumerate() {
                            let index = line_index * 2 + offset;
                            let mut value_row =
                                div().flex().items_center().min_h(px(32.0)).min_w_0();
                            if field.edit.is_some() {
                                let handles = &self.field_handles[index];
                                let focused = handles.value.is_focused(window);
                                let empty = field.value.is_empty();
                                let text = if empty {
                                    "Add".to_string()
                                } else {
                                    field.value.clone()
                                };
                                let value = div()
                                    .id(("sheet-field", index))
                                    .key_context("SheetField")
                                    .track_focus(&handles.value)
                                    .cursor_pointer()
                                    .min_w_0()
                                    .rounded(px(if focused { 6.0 } else { 4.0 }))
                                    .border_1()
                                    .border_color(if focused {
                                        colors.ink_3
                                    } else {
                                        transparent_black()
                                    })
                                    .ml(px(-5.0))
                                    .px(px(4.0))
                                    .my(px(-1.0))
                                    .text_body()
                                    .text_color(if empty { colors.ink_4 } else { colors.ink })
                                    .when(focused, |this| this.bg(colors.raised))
                                    .when(!focused, |this| {
                                        this.hover(move |style| style.bg(colors.raised))
                                    })
                                    .child(text);
                                value_row = value_row.child(value);

                                let quiet = if let Some(opens) = field.opens.clone() {
                                    Some(("Open", Some(opens)))
                                } else {
                                    match field.edit.as_ref().map(|spec| spec.kind) {
                                        Some(FieldKind::Email) if !empty => Some(("Write", None)),
                                        Some(FieldKind::Phone) if !empty => Some(("Call", None)),
                                        Some(FieldKind::Web) if !empty => Some(("Open", None)),
                                        _ => None,
                                    }
                                };
                                if let Some((word, opens)) = quiet {
                                    let action_focused = handles.action.is_focused(window);
                                    let word_color = if action_focused {
                                        colors.ink_3
                                    } else {
                                        colors.ink_3.opacity(0.0)
                                    };
                                    let mut word_element = div()
                                        .id(("sheet-field-word", index))
                                        .key_context("SheetField")
                                        .track_focus(&handles.action)
                                        .flex_none()
                                        .ml(px(8.0))
                                        .cursor_pointer()
                                        .text_meta()
                                        .text_color(word_color)
                                        .group_hover(line_group.clone(), move |style| {
                                            style.text_color(colors.ink_3)
                                        })
                                        .hover(|style| style.underline())
                                        .child(word);
                                    if let Some(opens) = opens {
                                        word_element = word_element.on_click(cx.listener(
                                            move |_, _, _, cx| {
                                                cx.emit(SheetEvent::Opened(opens.clone()))
                                            },
                                        ));
                                    }
                                    value_row = value_row.child(word_element);
                                }
                            } else {
                                let mut value = div()
                                    .id(("sheet-field", index))
                                    .min_w_0()
                                    .text_body()
                                    .text_color(colors.ink)
                                    .child(field.value.clone());
                                if let Some(opens) = field.opens.clone() {
                                    value = value
                                        .cursor_pointer()
                                        .hover(|style| style.underline())
                                        .on_click(cx.listener(move |_, _, _, cx| {
                                            cx.emit(SheetEvent::Opened(opens.clone()))
                                        }));
                                }
                                value_row = value_row.child(value);
                            }
                            let value_col =
                                div().flex().flex_col().flex_1().min_w_0().child(value_row);
                            field_line = field_line.child(
                                div()
                                    .flex()
                                    .items_start()
                                    .gap(px(12.0))
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .flex()
                                            .flex_none()
                                            .items_center()
                                            .h(px(32.0))
                                            .w(px(104.0))
                                            .text_body()
                                            .text_color(colors.ink_3)
                                            .child(field.label.clone()),
                                    )
                                    .child(value_col),
                            );
                        }
                        if line.len() == 1 {
                            field_line = field_line.child(div().flex_1().min_w_0());
                        }
                        block = block.child(field_line);
                    }
                    body = body.child(block);
                }

                let mut row_number = 0usize;
                for group in &sheet.groups {
                    body = body.child(
                        div()
                            .flex_none()
                            .flex()
                            .items_baseline()
                            .gap(px(6.0))
                            .pt(px(16.0))
                            .px(px(24.0))
                            .pb(px(8.0))
                            .border_t_1()
                            .border_color(colors.hairline)
                            .child(
                                div()
                                    .text_strong()
                                    .text_color(colors.ink)
                                    .child(group.name.clone()),
                            )
                            .child(
                                div()
                                    .text_meta()
                                    .text_color(colors.ink_3)
                                    .child(group.rows.len().to_string()),
                            ),
                    );
                    for row in &group.rows {
                        let mut line = div()
                            .id(("sheet-row", row_number))
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap(px(16.0))
                            .h(px(40.0))
                            .px(px(24.0))
                            .border_t_1()
                            .border_color(colors.hairline)
                            .text_body()
                            .text_color(colors.ink_2);
                        if let Some(opens) = row.opens.clone() {
                            line = line
                                .cursor_pointer()
                                .hover(move |style| style.bg(colors.raised))
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    cx.emit(SheetEvent::Opened(opens.clone()))
                                }));
                        }
                        body = body.child(
                            line.child(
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
                                    .text_right()
                                    .whitespace_nowrap()
                                    .text_color(colors.ink)
                                    .child(row.amount.clone()),
                            ),
                        );
                        row_number += 1;
                    }
                }

                if !sheet.memory.is_empty() {
                    body = body.child(
                        div()
                            .flex_none()
                            .flex()
                            .items_baseline()
                            .gap(px(6.0))
                            .pt(px(16.0))
                            .px(px(24.0))
                            .pb(px(8.0))
                            .border_t_1()
                            .border_color(colors.hairline)
                            .child(div().text_strong().text_color(colors.ink).child("Memory"))
                            .child(
                                div()
                                    .text_meta()
                                    .text_color(colors.ink_3)
                                    .child(sheet.memory.len().to_string()),
                            ),
                    );
                    for memory in &sheet.memory {
                        body = body.child(
                            div()
                                .flex_none()
                                .flex()
                                .items_start()
                                .gap(px(16.0))
                                .py(px(10.0))
                                .px(px(24.0))
                                .border_t_1()
                                .border_color(colors.hairline)
                                .text_body()
                                .text_color(colors.ink_3)
                                .child(
                                    div()
                                        .flex_none()
                                        .min_w(px(56.0))
                                        .whitespace_nowrap()
                                        .child(memory.day.clone()),
                                )
                                .child(div().flex_none().w(px(128.0)).child(memory.source.clone()))
                                .child(div().flex_1().min_w_0().child(quoted(&memory.quote, cx))),
                        );
                    }
                }

                root.child(head).child(body)
            }
        }
    }
}
