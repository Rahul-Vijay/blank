//! The menu on a column's name, the Columns list and the add-column form.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use blank_core::{ColumnKind, ListColumn};
use blank_ui::{RowMenu, RowMenuEvent, RowMenuItem};
use gpui::{
    AnyElement, Context, Entity, Focusable, IntoElement, Subscription, Window, div, prelude::*, px,
};

use super::ListView;

/// One column's menu and the subscription to what is taken from it.
struct ColumnMenuEntry {
    menu: Entity<RowMenu>,
    _events: Subscription,
}

/// What a list view keeps for arranging its columns.
#[derive(Default)]
pub(super) struct ColumnState {
    /// The view column name the pointer is over in the header row.
    hovered: Option<String>,
    /// Each column's menu, made the first time its mark is shown.
    menus: Rc<RefCell<HashMap<String, ColumnMenuEntry>>>,
}

impl ColumnState {
    /// Forgets the hovered column and every column's menu, so they are made again.
    pub(super) fn show(&mut self) {
        self.hovered = None;
        self.menus.borrow_mut().clear();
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
        let room = self.rooms[index];
        let is_name = self.name_column == Some(index);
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
        _column: &str,
        _which: usize,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) {
    }
}
