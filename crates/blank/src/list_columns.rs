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
    Anchor, AnchoredPositionMode, AnyElement, Bounds, Context, Entity, EventEmitter, FocusHandle,
    Focusable, IntoElement, Pixels, Render, Subscription, Window, anchored, canvas, deferred, div,
    point, prelude::*, px,
};

use crate::actions::{Dismiss, MoveDown, MoveUp, OpenRow};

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

/// The open Columns list and the subscription to what is chosen from it.
struct PopupEntry {
    list: Entity<ColumnsList>,
    _events: Subscription,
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
    /// The open Columns list, when one is shown.
    popup: Option<PopupEntry>,
    /// Where the Columns action stands on screen, for anchoring its list under it.
    action_bounds: Rc<RefCell<Option<Bounds<Pixels>>>>,
    /// The tab stop of the Columns action.
    action_focus: Rc<RefCell<Option<FocusHandle>>>,
}

/// What the Columns list tells its list.
#[derive(Clone, Debug, PartialEq, Eq)]
enum ColumnsListEvent {
    /// Show the hidden column with this view name again.
    Show(String),
    /// Put the list back as it was built.
    Reset,
    /// Open the form for a new column.
    AddColumn,
    /// The list was closed without choosing anything.
    Closed,
}

impl EventEmitter<ColumnsListEvent> for ColumnsList {}

/// One line of the Columns list.
enum ColumnsItem {
    /// A hidden column to show again.
    Hidden { column: String, label: String },
    /// A quiet line that cannot be chosen.
    Quiet(&'static str),
    /// A hairline between parts.
    Separator,
    /// Put the list back as it was built.
    Reset,
    /// Open the form for a new column.
    Add,
}

/// The short list anchored under the Columns action: each hidden column to show again,
/// Reset columns when the list has a look, and Add column.
struct ColumnsList {
    focus_handle: FocusHandle,
    items: Vec<ColumnsItem>,
    active: Option<usize>,
}

impl ColumnsList {
    /// Builds the list for the hidden columns and whether the list has a look.
    fn new(hidden: Vec<(String, String)>, has_look: bool, cx: &mut Context<Self>) -> Self {
        let mut items = Vec::new();
        if hidden.is_empty() {
            items.push(ColumnsItem::Quiet("No hidden columns."));
        } else {
            for (column, label) in hidden {
                items.push(ColumnsItem::Hidden { column, label });
            }
        }
        if has_look {
            items.push(ColumnsItem::Separator);
            items.push(ColumnsItem::Reset);
        }
        items.push(ColumnsItem::Separator);
        items.push(ColumnsItem::Add);
        let active = (0..items.len()).find(|&index| actionable(&items[index]));
        Self {
            focus_handle: cx.focus_handle().tab_stop(true),
            items,
            active,
        }
    }

    /// The first item that can be taken.
    fn first_enabled(&self) -> Option<usize> {
        (0..self.items.len()).find(|&index| actionable(&self.items[index]))
    }

    /// The last item that can be taken.
    fn last_enabled(&self) -> Option<usize> {
        (0..self.items.len())
            .rev()
            .find(|&index| actionable(&self.items[index]))
    }

    /// The next item after `from` that can be taken.
    fn next_enabled(&self, from: usize) -> Option<usize> {
        ((from + 1)..self.items.len()).find(|&index| actionable(&self.items[index]))
    }

    /// The item before `from` that can be taken.
    fn prev_enabled(&self, from: usize) -> Option<usize> {
        (0..from)
            .rev()
            .find(|&index| actionable(&self.items[index]))
    }

    /// Takes the item at `index`.
    fn take(&mut self, index: usize, cx: &mut Context<Self>) {
        let event = match self.items.get(index) {
            Some(ColumnsItem::Hidden { column, .. }) => ColumnsListEvent::Show(column.clone()),
            Some(ColumnsItem::Reset) => ColumnsListEvent::Reset,
            Some(ColumnsItem::Add) => ColumnsListEvent::AddColumn,
            _ => return,
        };
        cx.emit(event);
    }

    /// Takes the item under the keys.
    fn on_activate(&mut self, _: &OpenRow, _window: &mut Window, cx: &mut Context<Self>) {
        if let Some(index) = self.active {
            self.take(index, cx);
        }
        cx.stop_propagation();
    }

    /// Moves down through the items that can be taken.
    fn on_move_down(&mut self, _: &MoveDown, _window: &mut Window, cx: &mut Context<Self>) {
        let next = match self.active {
            Some(index) => self.next_enabled(index).or(Some(index)),
            None => self.first_enabled(),
        };
        if next != self.active {
            self.active = next;
            cx.notify();
        }
        cx.stop_propagation();
    }

    /// Moves up through the items that can be taken.
    fn on_move_up(&mut self, _: &MoveUp, _window: &mut Window, cx: &mut Context<Self>) {
        let previous = match self.active {
            Some(index) => self.prev_enabled(index).or(Some(index)),
            None => self.last_enabled(),
        };
        if previous != self.active {
            self.active = previous;
            cx.notify();
        }
        cx.stop_propagation();
    }

    /// Closes the list with Esc.
    fn on_dismiss(&mut self, _: &Dismiss, _window: &mut Window, cx: &mut Context<Self>) {
        cx.emit(ColumnsListEvent::Closed);
        cx.stop_propagation();
    }

    /// Closes the list when the pointer is pressed outside it.
    fn on_click_outside(
        &mut self,
        _event: &gpui::MouseDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.emit(ColumnsListEvent::Closed);
    }

    /// Notes whether the pointer is over an item that can be taken.
    fn on_item_hover(&mut self, index: usize, hovered: &bool, cx: &mut Context<Self>) {
        if *hovered && actionable(&self.items[index]) && self.active != Some(index) {
            self.active = Some(index);
            cx.notify();
        }
    }

    /// Takes an item clicked in the list and keeps the click in the list.
    fn on_item_click(&mut self, index: usize, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.take(index, cx);
    }
}

/// Whether an item of the Columns list can be taken.
fn actionable(item: &ColumnsItem) -> bool {
    matches!(
        item,
        ColumnsItem::Hidden { .. } | ColumnsItem::Reset | ColumnsItem::Add
    )
}

impl Focusable for ColumnsList {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for ColumnsList {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;
        let list_id = cx.entity_id();
        let entries = self
            .items
            .iter()
            .enumerate()
            .map(|(index, item)| match item {
                ColumnsItem::Hidden { column: _, label } => {
                    let active = self.active == Some(index);
                    div()
                        .id(("columns-list-item", index))
                        .flex()
                        .flex_none()
                        .items_center()
                        .h(px(32.0))
                        .px(px(12.0))
                        .text_body()
                        .text_color(colors.ink)
                        .when(active, |this| this.bg(colors.raised))
                        .cursor_pointer()
                        .hover(move |style| style.bg(colors.raised))
                        .on_hover(cx.listener(move |this, hovered, _window, cx| {
                            this.on_item_hover(index, hovered, cx)
                        }))
                        .on_click(cx.listener(move |this, _, _, cx| this.on_item_click(index, cx)))
                        .child(div().min_w_0().truncate().child(label.clone()))
                        .into_any_element()
                }
                ColumnsItem::Quiet(words) => div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(px(32.0))
                    .px(px(12.0))
                    .text_body()
                    .text_color(colors.ink_4)
                    .child(*words)
                    .into_any_element(),
                ColumnsItem::Separator => div()
                    .flex_none()
                    .h(px(1.0))
                    .my(px(4.0))
                    .bg(colors.hairline)
                    .into_any_element(),
                ColumnsItem::Reset | ColumnsItem::Add => {
                    let words = if matches!(item, ColumnsItem::Reset) {
                        "Reset columns"
                    } else {
                        "Add column"
                    };
                    let active = self.active == Some(index);
                    div()
                        .id(("columns-list-item", index))
                        .flex()
                        .flex_none()
                        .items_center()
                        .h(px(32.0))
                        .px(px(12.0))
                        .text_body()
                        .text_color(colors.ink)
                        .when(active, |this| this.bg(colors.raised))
                        .cursor_pointer()
                        .hover(move |style| style.bg(colors.raised))
                        .on_hover(cx.listener(move |this, hovered, _window, cx| {
                            this.on_item_hover(index, hovered, cx)
                        }))
                        .on_click(cx.listener(move |this, _, _, cx| this.on_item_click(index, cx)))
                        .child(div().min_w_0().truncate().child(words))
                        .into_any_element()
                }
            })
            .collect::<Vec<_>>();
        div()
            .id(("columns-list", list_id))
            .occlude()
            .track_focus(&self.focus_handle)
            .key_context("ColumnsList")
            .on_action(cx.listener(Self::on_activate))
            .on_action(cx.listener(Self::on_move_down))
            .on_action(cx.listener(Self::on_move_up))
            .on_action(cx.listener(Self::on_dismiss))
            .on_mouse_down_out(cx.listener(Self::on_click_outside))
            .flex()
            .flex_col()
            .min_w(px(160.0))
            .max_w(px(280.0))
            .py(px(4.0))
            .rounded(px(6.0))
            .bg(colors.window)
            .border_1()
            .border_color(colors.hairline_strong)
            .children(entries)
    }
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
        self.popup = None;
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

    /// Draws the quiet Columns action at the right end of the header row, and its short
    /// list anchored under it when it is open.
    pub(super) fn columns_action(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors;
        let focus = {
            let mut held = self.column_state.action_focus.borrow_mut();
            held.get_or_insert_with(|| cx.focus_handle().tab_stop(true))
                .clone()
        };
        let bounds_cell = self.column_state.action_bounds.clone();
        let action = div()
            .id("list-columns-action")
            .track_focus(&focus)
            .cursor_pointer()
            .text_meta()
            .text_color(colors.ink_3)
            .hover(move |style| style.text_color(colors.ink))
            .on_click(cx.listener(|this, _, window, cx| this.toggle_columns_list(window, cx)))
            .on_action(
                cx.listener(|this, _: &OpenRow, window, cx| this.open_columns_list(window, cx)),
            )
            .child("Columns");
        let mut wrapper = div().relative().flex_none().ml_auto().child(action).child(
            canvas(
                move |bounds, _, _| {
                    *bounds_cell.borrow_mut() = Some(bounds);
                },
                |_, _, _, _| {},
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        );
        if let Some(popup) = &self.column_state.popup {
            let position = match *self.column_state.action_bounds.borrow() {
                Some(bounds) => point(bounds.right(), bounds.bottom()),
                None => {
                    let entity = cx.entity().downgrade();
                    window.defer(cx, move |_window, cx| {
                        entity.update(cx, |_, cx| cx.notify()).ok();
                    });
                    point(px(0.0), px(0.0))
                }
            };
            wrapper = wrapper.child(
                deferred(
                    anchored()
                        .position_mode(AnchoredPositionMode::Window)
                        .anchor(Anchor::TopRight)
                        .position(position)
                        .offset(point(px(0.0), px(4.0)))
                        .snap_to_window_with_margin(px(8.0))
                        .child(popup.list.clone()),
                )
                .with_priority(100),
            );
        }
        wrapper.into_any_element()
    }

    /// Opens the Columns list, or closes it when it is open.
    fn toggle_columns_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.column_state.popup.is_some() {
            self.close_columns_list(window, cx);
        } else {
            self.open_columns_list(window, cx);
        }
    }

    /// Opens the Columns list under the Columns action.
    fn open_columns_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.column_state.popup.is_some() {
            return;
        }
        let Some((hidden, has_look)) = self.page.as_ref().map(|page| {
            let hidden = page
                .look
                .hidden
                .iter()
                .map(|name| (name.clone(), page.look.label_of(name)))
                .collect::<Vec<_>>();
            (hidden, !page.look.is_empty())
        }) else {
            return;
        };
        let list = cx.new(|cx| ColumnsList::new(hidden, has_look, cx));
        let handle = list.focus_handle(cx);
        let events = cx.subscribe_in(
            &list,
            window,
            |this: &mut ListView, _, event: &ColumnsListEvent, window, cx| match event {
                ColumnsListEvent::Show(column) => {
                    let column = column.clone();
                    this.close_columns_list(window, cx);
                    this.show_column(&column, cx);
                }
                ColumnsListEvent::Reset => {
                    this.close_columns_list(window, cx);
                    this.arrange_look(ListLook::default(), "Columns reset.", cx);
                }
                ColumnsListEvent::AddColumn => {
                    this.close_columns_list(window, cx);
                }
                ColumnsListEvent::Closed => this.close_columns_list(window, cx),
            },
        );
        self.column_state.popup = Some(PopupEntry {
            list,
            _events: events,
        });
        window.focus(&handle, cx);
        cx.notify();
    }

    /// Closes the Columns list and puts the keys back on the Columns action.
    fn close_columns_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.column_state.popup.take().is_some() {
            if let Some(focus) = self.column_state.action_focus.borrow().clone() {
                window.focus(&focus, cx);
            }
            cx.notify();
        }
    }

    /// Shows one hidden column again, at the place the look gives it.
    fn show_column(&mut self, column: &str, cx: &mut Context<Self>) {
        let Some(look) = self.page.as_ref().map(|page| page.look.clone()) else {
            return;
        };
        let mut hidden = look.hidden.clone();
        hidden.retain(|name| name != column);
        let next = ListLook { hidden, ..look };
        self.arrange_look(next, "Shown.", cx);
    }

    /// Sends a whole look for this list to the workspace, and says how it went.
    pub(super) fn arrange_look(
        &mut self,
        look: ListLook,
        words: &'static str,
        cx: &mut Context<Self>,
    ) {
        let list = self.list_id.clone().unwrap_or_default();
        self.arrange_list(list, look, Some(words), cx);
    }

    /// Sends a whole look for `list` to the workspace. `told` names the words for a toast
    /// with Undo when it was done; a glance from a toast passes `None`.
    fn arrange_list(
        &mut self,
        list: String,
        look: ListLook,
        told: Option<&'static str>,
        cx: &mut Context<Self>,
    ) {
        let before = self
            .page
            .as_ref()
            .map(|page| page.look.clone())
            .unwrap_or_default();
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
                this.arrange_finished(&list, before, told, result, cx)
            })
            .ok();
        })
        .detach();
    }

    /// Takes how arranging a list's columns went.
    fn arrange_finished(
        &mut self,
        list: &str,
        before: ListLook,
        told: Option<&'static str>,
        result: anyhow::Result<blank_protocol::Arranged>,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(arranged) if arranged.done => {
                tracing::info!(list, "a list's columns were arranged");
                if let Some(words) = told {
                    cx.emit(super::ListEvent::Arranged {
                        list: list.to_string(),
                        words: words.to_string(),
                        before,
                    });
                }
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

    /// Sends one more arrange putting back a look a toast's Undo carries, which may be
    /// for another list than the one on screen.
    pub fn arrange_again(&mut self, list: &str, look: ListLook, cx: &mut Context<Self>) {
        self.arrange_list(list.to_string(), look, None, cx);
    }
}
