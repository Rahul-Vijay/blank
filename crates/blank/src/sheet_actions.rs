//! A sheet's actions: its buttons and the form that asks before one runs.

use blank_core::ActionButton;
use blank_ui::Button;
use gpui::{
    AnyElement, Context, FocusHandle, IntoElement, SharedString, Window, div, prelude::*, px,
};

use crate::sheet::SheetView;

/// How many actions a sheet shows as buttons before the rest go under a menu.
const MOST_BUTTONS: usize = 3;

/// The actions a sheet offers and what is open for them.
pub struct SheetActions {
    /// The actions the sheet offered when it was last read.
    offered: Vec<ActionButton>,
    /// The tab stops of the buttons shown in the header row.
    handles: Vec<FocusHandle>,
}

impl Default for SheetActions {
    fn default() -> Self {
        Self::new()
    }
}

impl SheetActions {
    /// A sheet with no actions shown yet.
    pub fn new() -> Self {
        Self {
            offered: Vec::new(),
            handles: Vec::new(),
        }
    }

    /// Takes what the sheet offers now.
    pub fn sync(&mut self, actions: &[ActionButton], cx: &mut Context<SheetView>) {
        let wanted = actions.len().min(MOST_BUTTONS);
        while self.handles.len() < wanted {
            self.handles.push(cx.focus_handle().tab_stop(true));
        }
        self.handles.truncate(wanted);
        self.offered = actions.to_vec();
    }

    /// The row of action buttons under the sheet's title.
    pub fn render_row(&self, _window: &mut Window, _cx: &mut Context<SheetView>) -> AnyElement {
        let mut row = div().flex().items_center().gap(px(8.0)).mt(px(12.0));
        for (index, action) in self.offered.iter().take(MOST_BUTTONS).enumerate() {
            let label: SharedString = action.label.clone().into();
            let button = if index == 0 {
                Button::new(("sheet-action", index), label)
            } else {
                Button::new(("sheet-action", index), label).text()
            };
            let mut slot = div()
                .id(("sheet-action-slot", index))
                .flex()
                .items_center()
                .min_w_0()
                .max_w(px(200.0))
                .truncate();
            if let Some(handle) = self.handles.get(index) {
                slot = slot.track_focus(handle).key_context("SheetAction");
            }
            row = row.child(slot.child(button));
        }
        row.into_any_element()
    }
}
