//! A sheet's actions: its buttons and the form that asks before one runs.

use blank_core::{ActionButton, Json, JsonMap, Origin};
use blank_protocol::Changed;
use blank_theme::ActiveTheme;
use blank_ui::{Button, TextStyles, ToastTone};
use gpui::{
    AnyElement, Context, FocusHandle, IntoElement, SharedString, Window, div, prelude::*, px,
};

use crate::actions::FormActivate;
use crate::sheet::{SheetEvent, SheetView};

/// How many actions a sheet shows as buttons before the rest go under a menu.
const MOST_BUTTONS: usize = 3;

/// The actions a sheet offers and what is open for them.
pub struct SheetActions {
    /// The actions the sheet offered when it was last read.
    offered: Vec<ActionButton>,
    /// The tab stops of the buttons shown in the header row.
    handles: Vec<FocusHandle>,
    /// Whether an action is running right now.
    running: bool,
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
            running: false,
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
    pub fn render_row(&self, _window: &mut Window, cx: &mut Context<SheetView>) -> AnyElement {
        let colors = cx.theme().colors;
        let mut row = div().flex().items_center().gap(px(8.0)).mt(px(12.0));
        for (index, action) in self.offered.iter().take(MOST_BUTTONS).enumerate() {
            let label: SharedString = action.label.clone().into();
            let button = if index == 0 {
                Button::new(("sheet-action", index), label)
            } else {
                Button::new(("sheet-action", index), label).text()
            }
            .disabled(self.running);
            let mut slot = div()
                .id(("sheet-action-slot", index))
                .flex()
                .items_center()
                .min_w_0()
                .max_w(px(200.0))
                .truncate();
            if !self.running
                && let Some(handle) = self.handles.get(index)
            {
                slot = slot
                    .track_focus(handle)
                    .key_context("SheetAction")
                    .on_click(cx.listener(move |this, _, _, cx| this.click_action(index, cx)))
                    .on_action(cx.listener(move |this, _: &FormActivate, _, cx| {
                        this.click_action(index, cx)
                    }));
            }
            row = row.child(slot.child(button));
        }
        if self.running {
            row = row.child(div().text_meta().text_color(colors.ink_3).child("Working"));
        }
        row.into_any_element()
    }
}

impl SheetView {
    /// A click or Enter on an action's button.
    pub(crate) fn click_action(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.actions.running {
            return;
        }
        let Some(action) = self.actions.offered.get(index).cloned() else {
            return;
        };
        if !action.ask.is_empty() {
            return;
        }
        self.run_action(action.act, Json::Object(JsonMap::new()), cx);
    }

    /// Runs an action from this sheet with the input its form built.
    pub(crate) fn run_action(&mut self, act: String, input: Json, cx: &mut Context<Self>) {
        if self.actions.running {
            return;
        }
        let Some(store) = self.store_handle() else {
            return;
        };
        let Some(at) = self.sheet_origin() else {
            return;
        };
        self.actions.running = true;
        cx.notify();
        tracing::info!(act = %act, "running an action from a sheet");
        let Some(task) = store.read(cx).act(Origin::Sheet { at }, &act, input, cx) else {
            self.actions.running = false;
            cx.notify();
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = task.await;
            if result.is_err() {
                tracing::warn!("an action from a sheet did not answer");
            }
            this.update(cx, |this, cx| this.action_done(result, cx))
                .ok();
        })
        .detach();
    }

    /// Takes the answer to an action run from this sheet.
    fn action_done(&mut self, result: anyhow::Result<Changed>, cx: &mut Context<Self>) {
        self.actions.running = false;
        if let Ok(Changed {
            done: true,
            change,
            said,
            ..
        }) = result
        {
            let words = said
                .filter(|words| !words.is_empty())
                .unwrap_or_else(|| "Done".to_string());
            cx.emit(SheetEvent::Told {
                words,
                tone: ToastTone::Good,
                undo: change,
            });
        }
        cx.notify();
    }
}
