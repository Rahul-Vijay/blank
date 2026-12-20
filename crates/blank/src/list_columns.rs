//! The menu on a column's name, the Columns list and the add-column form.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use blank_core::{ColumnKind, ListColumn, ListLook};
use blank_theme::ActiveTheme;
use blank_ui::{
    RowMenu, RowMenuEvent, RowMenuItem, TextInput, TextInputEvent, TextStyles, ToastTone,
};
use gpui::{
    AnyElement, Context, Entity, Focusable, IntoElement, Subscription, Window, div, prelude::*, px,
};

use super::ListView;

/// One column's menu and the subscription to what is taken from it.
struct ColumnMenuEntry {
    menu: Entity<RowMenu>,
    _events: Subscription,
}

/// A column being renamed in place in the header row.
struct RenameState {
    /// The view column name being renamed.
    column: String,
    /// The field holding the name being typed.
    input: Entity<TextInput>,
    /// Tells when the field's text changed or Enter was pressed.
    _events: Subscription,
    /// Saves the new name when the field leaves the keys.
    _blur: Subscription,
}

/// What a list view keeps for arranging its columns.
#[derive(Default)]
pub(super) struct ColumnState {
    /// The view column name the pointer is over in the header row.
    hovered: Option<String>,
    /// Each column's menu, made the first time its mark is shown.
    menus: Rc<RefCell<HashMap<String, ColumnMenuEntry>>>,
    /// The field renaming a column in place, when one is open.
    rename: Option<RenameState>,
}

/// The view's columns in the person's order, with every hidden column the look places
/// kept where it stands.
fn current_order(look: &ListLook, visible: &[String]) -> Vec<String> {
    let mut order: Vec<String> = look
        .order
        .iter()
        .filter(|name| visible.contains(name) || look.hidden.contains(name))
        .cloned()
        .collect();
    for name in visible {
        if !order.contains(name) {
            order.push(name.clone());
        }
    }
    order
}

/// The look with one shown column moved one place left or right among the shown columns.
/// `None` when it cannot move that way.
fn moved_look(look: &ListLook, visible: &[String], column: &str, left: bool) -> Option<ListLook> {
    let index = visible.iter().position(|name| name == column)?;
    let target = if left {
        index.checked_sub(1)?
    } else {
        index + 1
    };
    if target >= visible.len() {
        return None;
    }
    let other = &visible[target];
    let mut order = current_order(look, visible);
    let from = order.iter().position(|name| name == column)?;
    let to = order.iter().position(|name| name == other)?;
    order.swap(from, to);
    Some(ListLook {
        order,
        hidden: look.hidden.clone(),
        labels: look.labels.clone(),
    })
}

/// The look with one shown column hidden, keeping the place it had among the others so
/// showing it again puts it back there.
fn hidden_look(look: &ListLook, visible: &[String], column: &str) -> ListLook {
    let order = current_order(look, visible);
    let mut hidden = look.hidden.clone();
    if !hidden.iter().any(|name| name == column) {
        hidden.push(column.to_string());
    }
    ListLook {
        order,
        hidden,
        labels: look.labels.clone(),
    }
}

impl ColumnState {
    /// Forgets the hovered column and every column's menu, so they are made again.
    pub(super) fn show(&mut self) {
        self.hovered = None;
        self.menus.borrow_mut().clear();
        self.rename = None;
    }

    /// Drops everything the header row was showing, when the list is cleared.
    pub(super) fn clear(&mut self) {
        self.show();
    }
}

impl ListView {
    /// Draws one header cell: its label, or the field renaming it, and its menu mark when
    /// the pointer is over it or it has the keys.
    pub(super) fn column_header_cell(
        &self,
        index: usize,
        column: &ListColumn,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = cx.theme().colors;
        let room = self.rooms[index];
        let is_name = self.name_column == Some(index);
        if let Some(rename) = self
            .column_state
            .rename
            .as_ref()
            .filter(|rename| rename.column == column.name)
        {
            let editor = div()
                .w_full()
                .h(px(28.0))
                .flex()
                .items_center()
                .px(px(8.0))
                .rounded(px(6.0))
                .border_1()
                .border_color(colors.ink_3)
                .bg(colors.raised)
                .overflow_hidden()
                .text_body()
                .text_color(colors.ink)
                .child(rename.input.clone());
            return super::cell(room, is_name)
                .relative()
                .child(editor)
                .into_any_element();
        }
        let mut header_cell = super::cell(room, is_name).relative();
        if column.kind == ColumnKind::Number {
            header_cell = header_cell.text_right();
        }
        header_cell = header_cell.child(self.sort_name(index, column, cx));

        let count = self.page.as_ref().map_or(0, |page| page.columns.len());
        let menu = self.ensure_column_menu(&column.name, index, count, window, cx);
        let menu_open = menu.read(cx).is_open();
        let menu_focused = menu.focus_handle(cx).is_focused(window);
        let hovered = self.column_state.hovered.as_deref() == Some(column.name.as_str());
        let show = hovered || menu_open || menu_focused;
        let name = column.name.clone();
        let header_cell = header_cell
            .id(("list-column-header", index))
            .on_hover(cx.listener(move |this, hovered: &bool, _window, cx| {
                let changed = if *hovered {
                    if this.column_state.hovered.as_deref() == Some(name.as_str()) {
                        false
                    } else {
                        this.column_state.hovered = Some(name.clone());
                        true
                    }
                } else if this.column_state.hovered.as_deref() == Some(name.as_str()) {
                    this.column_state.hovered = None;
                    true
                } else {
                    false
                };
                if changed {
                    cx.notify();
                }
            }))
            .child(
                div()
                    .absolute()
                    .right(px(0.0))
                    .top(px(4.0))
                    .opacity(if show { 1.0 } else { 0.0 })
                    .child(menu),
            );
        header_cell.into_any_element()
    }

    /// The menu of one column, made the first time its mark is shown.
    fn ensure_column_menu(
        &self,
        column: &str,
        index: usize,
        count: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<RowMenu> {
        if let Some(entry) = self.column_state.menus.borrow().get(column) {
            return entry.menu.clone();
        }
        let mut left = RowMenuItem::new("Move left");
        if index == 0 {
            left = left.disabled();
        }
        let mut right = RowMenuItem::new("Move right");
        if index + 1 >= count {
            right = right.disabled();
        }
        let mut hide = RowMenuItem::new("Hide");
        if count <= 1 {
            hide = hide.disabled();
        }
        let items = vec![RowMenuItem::new("Rename"), left, right, hide];
        let menu = cx.new(|cx| RowMenu::new(items, cx));
        let name = column.to_string();
        let events = cx.subscribe_in(
            &menu,
            window,
            move |this, _, event: &RowMenuEvent, window, cx| {
                let RowMenuEvent::Taken(which) = event;
                this.column_menu_taken(&name, *which, window, cx);
            },
        );
        self.column_state.menus.borrow_mut().insert(
            column.to_string(),
            ColumnMenuEntry {
                menu: menu.clone(),
                _events: events,
            },
        );
        menu
    }

    /// Takes one of the four things a column's menu offers.
    fn column_menu_taken(
        &mut self,
        column: &str,
        which: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((look, visible)) = self.page.as_ref().map(|page| {
            (
                page.look.clone(),
                page.columns
                    .iter()
                    .map(|column| column.name.clone())
                    .collect::<Vec<_>>(),
            )
        }) else {
            return;
        };
        match which {
            0 => self.start_rename(column, window, cx),
            1 => {
                if let Some(next) = moved_look(&look, &visible, column, true) {
                    self.arrange_look(next, "Moved.", cx);
                }
            }
            2 => {
                if let Some(next) = moved_look(&look, &visible, column, false) {
                    self.arrange_look(next, "Moved.", cx);
                }
            }
            3 if visible.len() > 1 => {
                let next = hidden_look(&look, &visible, column);
                self.arrange_look(next, "Hidden.", cx);
            }
            _ => {}
        }
    }

    /// Turns a column's name into a text field in place, holding its label all selected.
    fn start_rename(&mut self, column: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(label) = self
            .page
            .as_ref()
            .and_then(|page| page.columns.iter().find(|part| part.name == column))
            .map(|part| part.label.clone())
        else {
            return;
        };
        let input = cx.new(|cx| TextInput::new(window, cx));
        input.update(cx, |input, cx| {
            input.set_text(label, cx);
            input.select_all(cx);
        });
        let handle = input.focus_handle(cx);
        let name = column.to_string();
        let changed = input.clone();
        let events = cx.subscribe_in(
            &input,
            window,
            move |this: &mut ListView, _, event: &TextInputEvent, _window, cx| match event {
                TextInputEvent::Changed => {
                    let text = changed.read(cx).text().to_string();
                    if text.chars().count() > 60 {
                        let cut: String = text.chars().take(60).collect();
                        changed.update(cx, |input, cx| input.set_text(cut, cx));
                    }
                    cx.notify();
                }
                TextInputEvent::Submitted(_) => {
                    if this
                        .column_state
                        .rename
                        .as_ref()
                        .is_some_and(|rename| rename.column == name)
                    {
                        this.finish_rename(true, cx);
                    }
                }
            },
        );
        let blur_name = column.to_string();
        let blur = cx.on_blur(&handle, window, move |this: &mut ListView, _window, cx| {
            if this
                .column_state
                .rename
                .as_ref()
                .is_some_and(|rename| rename.column == blur_name)
            {
                this.finish_rename(true, cx);
            }
        });
        self.column_state.rename = Some(RenameState {
            column: column.to_string(),
            input,
            _events: events,
            _blur: blur,
        });
        window.focus(&handle, cx);
        cx.notify();
    }

    /// Saves the name being typed, or puts back what was there, and closes the field.
    fn finish_rename(&mut self, save: bool, cx: &mut Context<Self>) {
        let Some(rename) = self.column_state.rename.take() else {
            return;
        };
        if !save {
            cx.notify();
            return;
        }
        let Some((column, current)) = self.page.as_ref().and_then(|page| {
            page.columns
                .iter()
                .find(|column| column.name == rename.column)
                .map(|column| (column.name.clone(), page.look.clone()))
        }) else {
            cx.notify();
            return;
        };
        let text = rename.input.read(cx).text().to_string();
        let label: String = text.trim().chars().take(60).collect();
        let mut labels = current.labels.clone();
        if label.is_empty() || label == column {
            labels.remove(&column);
        } else {
            labels.insert(column, label);
        }
        if labels != current.labels {
            let look = ListLook { labels, ..current };
            self.arrange_look(look, "Renamed.", cx);
        }
        cx.notify();
    }

    /// Esc gives up a rename and puts back the name that was there.
    pub(super) fn dismiss_columns(&mut self, cx: &mut Context<Self>) -> bool {
        if self.column_state.rename.take().is_some() {
            cx.notify();
            return true;
        }
        false
    }

    /// Sends a whole look for this list to the workspace, and says how it went.
    pub(super) fn arrange_look(
        &mut self,
        look: ListLook,
        words: &'static str,
        cx: &mut Context<Self>,
    ) {
        let list = self.list_id.clone().unwrap_or_default();
        let Some(asked) = self
            .store
            .as_ref()
            .and_then(|store| store.read(cx).arrange(&list, look, cx))
        else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = asked.await;
            this.update(cx, |this, cx| {
                this.arrange_finished(&list, words, result, cx)
            })
            .ok();
        })
        .detach();
    }

    /// Takes how arranging this list's columns went.
    fn arrange_finished(
        &mut self,
        list: &str,
        words: &'static str,
        result: anyhow::Result<blank_protocol::Arranged>,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(arranged) if arranged.done => {
                tracing::info!(list, "a list's columns were arranged");
                self.tell(words, ToastTone::Good, None, cx);
            }
            Ok(arranged) => {
                tracing::info!(list, "a list arrangement was refused");
                let words = arranged.refusal.unwrap_or_else(|| {
                    "This could not be saved, and nothing was changed.".to_string()
                });
                self.tell(words, ToastTone::Bad, None, cx);
            }
            Err(_) => {
                tracing::warn!(list, "a list arrangement did not go through");
                self.tell(
                    "Blank could not save this. Nothing was changed.",
                    ToastTone::Bad,
                    None,
                    cx,
                );
            }
        }
    }
}
