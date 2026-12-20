//! Rows a person ticked in a list: kept by their keys, the changes one call makes for
//! them, and the quiet line shown above the column names while any are ticked.

use blank_core::{Json, JsonMap};
use blank_theme::ActiveTheme;
use blank_ui::TextStyles;
use gpui::{Context, EventEmitter, IntoElement, Render, Window, div, prelude::*, px};

/// What the selection line tells the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SelectionEvent {
    /// The person asked to delete every ticked row.
    Delete,
}

impl EventEmitter<SelectionEvent> for SelectionBar {}

/// The quiet line above a list's column names while rows are ticked.
pub struct SelectionBar {
    count: usize,
    can_delete: bool,
}

impl SelectionBar {
    /// Makes the line for `count` ticked rows, offering Delete when `can_delete` is true.
    pub fn new(_window: &mut Window, count: usize, can_delete: bool) -> Self {
        Self { count, can_delete }
    }

    /// How many rows the line says are ticked.
    pub fn count(&self) -> usize {
        self.count
    }

    /// Shows a new count of ticked rows.
    pub fn set_count(&mut self, count: usize, cx: &mut Context<Self>) {
        if self.count != count {
            self.count = count;
            cx.notify();
        }
    }
}

/// The words that say how many rows are ticked, such as `3 selected`.
pub(crate) fn selected_words(count: usize) -> String {
    format!("{count} selected")
}

/// One delete change for each of `keys`, in the list's `table`.
pub(crate) fn delete_changes(table: &str, keys: &[Json]) -> Vec<Json> {
    keys.iter()
        .map(|key| {
            let mut change = JsonMap::new();
            change.insert("op".to_string(), Json::String("delete".to_string()));
            change.insert("table".to_string(), Json::String(table.to_string()));
            change.insert("key".to_string(), key.clone());
            Json::Object(change)
        })
        .collect()
}

/// Whether `keys` holds `key`.
pub(crate) fn holds(keys: &[Json], key: &Json) -> bool {
    keys.iter().any(|held| held == key)
}

/// Adds or removes `key` from `keys`, keeping the order the rows were ticked in.
pub(crate) fn set_held(keys: &mut Vec<Json>, key: Json, held: bool) {
    if held {
        if !holds(keys, &key) {
            keys.push(key);
        }
    } else {
        keys.retain(|held_key| held_key != &key);
    }
}

/// Keeps only the keys that are still among `row_keys`, in the order they were ticked.
pub(crate) fn prune(keys: &mut Vec<Json>, row_keys: &[Json]) {
    keys.retain(|key| row_keys.contains(key));
}

impl Render for SelectionBar {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(40.0))
            .px(px(24.0))
            .bg(colors.raised)
            .text_body()
            .child(
                div()
                    .flex()
                    .flex_1()
                    .items_center()
                    .text_color(colors.ink)
                    .child(selected_words(self.count)),
            )
            .when(self.can_delete, |this| {
                this.child(
                    div()
                        .id("list-selection-delete")
                        .text_body()
                        .text_color(colors.red)
                        .cursor_pointer()
                        .hover(move |style| style.underline())
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(SelectionEvent::Delete)))
                        .child("Delete"),
                )
            })
    }
}
