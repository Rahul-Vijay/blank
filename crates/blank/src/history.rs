//! The history section at the end of a sheet: what happened to the thing, who did it and
//! when, newest first.

use std::cell::RefCell;
use std::collections::HashMap;

use blank_core::{
    History, HistoryChange, HistoryEntry, HistoryWhat, HistoryWho, Json, Origin, RowRef, Sheet,
    SheetRef,
};
use blank_theme::{ActiveTheme, ThemeColors};
use blank_ui::{Button, TextStyles};
use gpui::{
    Context, Div, Entity, EntityId, FocusHandle, Stateful, Window, div, prelude::*, px,
    transparent_black,
};

use crate::actions::OpenRow;
use crate::sheet::SheetView;
use crate::store::Store;

/// How many history lines the sheet asks for at a time.
const PAGE: u32 = 20;

thread_local! {
    static HISTORIES: RefCell<HashMap<EntityId, SheetHistory>> = RefCell::new(HashMap::new());
}

/// Where reading a sheet's history stands.
enum Load {
    Reading,
    Ready {
        entries: Vec<HistoryEntry>,
        more: bool,
    },
    Failed,
}

/// What the history section of one sheet view holds. It lives beside the view, keyed by
/// its entity id, so the sheet view itself only draws the section after its Memory.
struct SheetHistory {
    /// Which read this state belongs to. An answer for an older read is dropped.
    epoch: u64,
    load: Load,
    /// Where the history was asked from.
    origin: Origin,
    /// The row the sheet declares.
    row: RowRef,
    /// Where the next page of a long history is asked from.
    store: Option<Entity<Store>>,
    /// The focus stop of `Show more`.
    focus: FocusHandle,
    /// Whether the next page is being read.
    loading_more: bool,
    /// Whether reading the next page failed.
    more_failed: bool,
}

/// What the section draws after the sheet's Memory.
enum SectionLoad {
    Failed,
    Ready {
        entries: Vec<HistoryEntry>,
        more: bool,
    },
}

/// What the section draws right now.
struct Section {
    load: SectionLoad,
    focus: FocusHandle,
    loading_more: bool,
    more_failed: bool,
}

/// Reads a sheet's history from the newest, or clears it when the sheet has no row.
pub(crate) fn load(
    cx: &mut Context<SheetView>,
    at: &SheetRef,
    row: Option<&RowRef>,
    store: Entity<Store>,
) {
    let id = cx.entity_id();
    let Some(row) = row.cloned() else {
        HISTORIES.with(|histories| {
            histories.borrow_mut().remove(&id);
        });
        cx.notify();
        return;
    };
    let origin = Origin::Sheet { at: at.clone() };
    let focus = cx.focus_handle().tab_stop(true);
    let epoch = HISTORIES.with(|histories| {
        let mut map = histories.borrow_mut();
        let epoch = map.get(&id).map_or(1, |state| state.epoch.wrapping_add(1));
        map.insert(
            id,
            SheetHistory {
                epoch,
                load: Load::Reading,
                origin: origin.clone(),
                row: row.clone(),
                store: Some(store.clone()),
                focus,
                loading_more: false,
                more_failed: false,
            },
        );
        epoch
    });
    let Some(task) = store.read(cx).history(row, origin, PAGE, 0, cx) else {
        finish_load(cx, epoch, None);
        return;
    };
    cx.spawn(async move |this, cx| {
        let result = task.await.ok();
        this.update(cx, |_view, cx| finish_load(cx, epoch, result))
            .ok();
    })
    .detach();
    cx.notify();
}

/// Clears the history when the sheet cannot be shown.
pub(crate) fn clear(cx: &mut Context<SheetView>) {
    let id = cx.entity_id();
    HISTORIES.with(|histories| {
        histories.borrow_mut().remove(&id);
    });
    cx.notify();
}

/// Takes the answer to a read from the newest, dropping one for an older read.
fn finish_load(cx: &mut Context<SheetView>, epoch: u64, result: Option<History>) {
    let id = cx.entity_id();
    let updated = HISTORIES.with(|histories| {
        let mut map = histories.borrow_mut();
        let Some(state) = map.get_mut(&id) else {
            return false;
        };
        if state.epoch != epoch {
            return false;
        }
        state.load = match result {
            Some(history) => Load::Ready {
                entries: history.entries,
                more: history.more,
            },
            None => Load::Failed,
        };
        state.loading_more = false;
        state.more_failed = false;
        true
    });
    if updated {
        cx.notify();
    }
}

/// Asks for the next page of a long history and adds it below what is shown.
fn start_more(cx: &mut Context<SheetView>) {
    let id = cx.entity_id();
    let request = HISTORIES.with(|histories| {
        let mut map = histories.borrow_mut();
        let state = map.get_mut(&id)?;
        let Load::Ready { entries, more } = &state.load else {
            return None;
        };
        if !*more || state.loading_more {
            return None;
        }
        let store = state.store.clone()?;
        let origin = state.origin.clone();
        let row = state.row.clone();
        let offset = u32::try_from(entries.len()).unwrap_or(u32::MAX);
        let epoch = state.epoch;
        state.loading_more = true;
        state.more_failed = false;
        Some((store, origin, row, offset, epoch))
    });
    let Some((store, origin, row, offset, epoch)) = request else {
        return;
    };
    let Some(task) = store.read(cx).history(row, origin, PAGE, offset, cx) else {
        finish_more(cx, epoch, None);
        return;
    };
    cx.spawn(async move |this, cx| {
        let result = task.await.ok();
        this.update(cx, |_view, cx| finish_more(cx, epoch, result))
            .ok();
    })
    .detach();
    cx.notify();
}

/// Takes the answer to a request for more entries, dropping one for an older read.
fn finish_more(cx: &mut Context<SheetView>, epoch: u64, result: Option<History>) {
    let id = cx.entity_id();
    let updated = HISTORIES.with(|histories| {
        let mut map = histories.borrow_mut();
        let Some(state) = map.get_mut(&id) else {
            return false;
        };
        if state.epoch != epoch || !state.loading_more {
            return false;
        }
        state.loading_more = false;
        match result {
            Some(history) => {
                if let Load::Ready { entries, more } = &mut state.load {
                    entries.extend(history.entries);
                    *more = history.more;
                }
                state.more_failed = false;
            }
            None => state.more_failed = true,
        }
        true
    });
    if updated {
        cx.notify();
    }
}

impl SheetView {
    /// Shows a history in the picture tool without a server.
    pub fn preview_history(
        &mut self,
        entries: Vec<HistoryEntry>,
        more: bool,
        cx: &mut Context<Self>,
    ) {
        let id = cx.entity_id();
        let focus = cx.focus_handle().tab_stop(true);
        HISTORIES.with(|histories| {
            histories.borrow_mut().insert(
                id,
                SheetHistory {
                    epoch: 1,
                    load: Load::Ready { entries, more },
                    origin: Origin::Sheet {
                        at: SheetRef {
                            kind: String::new(),
                            key: String::new(),
                        },
                    },
                    row: RowRef {
                        table: String::new(),
                        key: Json::Null,
                    },
                    store: None,
                    focus,
                    loading_more: false,
                    more_failed: false,
                },
            );
        });
        cx.notify();
    }
}

/// The state of the history section, copied out of the thread-local map for one draw.
fn snapshot(cx: &mut Context<SheetView>) -> Option<Section> {
    let id = cx.entity_id();
    HISTORIES.with(|histories| {
        let map = histories.borrow();
        let state = map.get(&id)?;
        let load = match &state.load {
            Load::Reading => return None,
            Load::Failed => SectionLoad::Failed,
            Load::Ready { entries, more } => SectionLoad::Ready {
                entries: entries.clone(),
                more: *more,
            },
        };
        Some(Section {
            load,
            focus: state.focus.clone(),
            loading_more: state.loading_more,
            more_failed: state.more_failed,
        })
    })
}

/// Draws the history section after the sheet's Memory, when the sheet has a row and its
/// history has answered.
pub(crate) fn section(
    body: Stateful<Div>,
    sheet: &Sheet,
    window: &mut Window,
    cx: &mut Context<SheetView>,
) -> Stateful<Div> {
    if sheet.row.is_none() {
        return body;
    }
    let Some(snapshot) = snapshot(cx) else {
        return body;
    };
    let colors = cx.theme().colors;
    let inner = draw_entries(
        div().flex().flex_col().w_full().child(heading(colors)),
        &snapshot,
        window,
        colors,
        cx,
    );
    body.child(inner)
}

/// Draws the history entries and any message or `Show more` action.
fn draw_entries(
    mut container: Div,
    section: &Section,
    window: &mut Window,
    colors: ThemeColors,
    cx: &mut Context<SheetView>,
) -> Div {
    match &section.load {
        SectionLoad::Failed => container.child(
            div()
                .flex_none()
                .py(px(10.0))
                .px(px(24.0))
                .border_t_1()
                .border_color(colors.hairline)
                .text_body()
                .text_color(colors.ink_3)
                .child("Blank could not read the history."),
        ),
        SectionLoad::Ready { entries, more } if entries.is_empty() && !*more => container.child(
            div()
                .flex_none()
                .py(px(10.0))
                .px(px(24.0))
                .border_t_1()
                .border_color(colors.hairline)
                .text_body()
                .text_color(colors.ink_3)
                .child("Nothing has changed yet."),
        ),
        SectionLoad::Ready { entries, more } => {
            let last = entries.len().saturating_sub(1);
            for (index, entry) in entries.iter().enumerate() {
                container = container.child(entry_row(entry, index < last, colors));
            }
            if section.more_failed {
                container = container.child(
                    div()
                        .flex_none()
                        .py(px(10.0))
                        .px(px(24.0))
                        .border_t_1()
                        .border_color(colors.hairline)
                        .text_body()
                        .text_color(colors.ink_3)
                        .child("Blank could not read the history."),
                );
            }
            if *more {
                container = container.child(show_more_row(
                    &section.focus,
                    section.loading_more,
                    window,
                    colors,
                    cx,
                ));
            }
            container
        }
    }
}

/// The `Show more` text action under the last history line. It is a tab stop and Enter
/// asks for the next page.
fn show_more_row(
    focus: &FocusHandle,
    loading: bool,
    window: &mut Window,
    colors: ThemeColors,
    cx: &mut Context<SheetView>,
) -> Div {
    let focused = focus.is_focused(window);
    div()
        .flex_none()
        .flex()
        .items_center()
        .py(px(10.0))
        .px(px(24.0))
        .border_t_1()
        .border_color(colors.hairline)
        .child(
            div()
                .id("history-show-more")
                .track_focus(focus)
                .rounded(px(4.0))
                .border_1()
                .border_color(if focused {
                    colors.ink_3
                } else {
                    transparent_black()
                })
                .px(px(4.0))
                .my(px(-1.0))
                .ml(px(-5.0))
                .on_action(cx.listener(|_, _: &OpenRow, _, cx| start_more(cx)))
                .child(
                    Button::new("history-show-more-button", "Show more")
                        .text()
                        .disabled(loading)
                        .on_click(cx.listener(|_, _, _, cx| start_more(cx))),
                ),
        )
}

/// The History heading, matching the Memory heading.
fn heading(colors: ThemeColors) -> Div {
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
        .child(div().text_strong().text_color(colors.ink).child("History"))
}

/// One history entry: its date in a small column, then who did it and what changed.
fn entry_row(entry: &HistoryEntry, line: bool, colors: ThemeColors) -> Div {
    let mut row = div()
        .flex()
        .items_start()
        .gap(px(10.0))
        .py(px(9.0))
        .pb(px(10.0))
        .child(
            div()
                .flex_none()
                .w(px(44.0))
                .text_body()
                .text_color(colors.soft)
                .child(entry.at.clone()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_strong()
                        .text_color(colors.ink)
                        .child(who_words(entry)),
                )
                .child(
                    div()
                        .text_body()
                        .text_color(colors.soft)
                        .child(what_words(entry)),
                ),
        );
    if line {
        row = row.border_b_1().border_color(colors.line);
    }
    row
}

/// The words for who did it.
fn who_words(entry: &HistoryEntry) -> String {
    match (&entry.person, entry.who) {
        (Some(name), HistoryWho::You) => name.clone(),
        (Some(name), HistoryWho::Ai) => format!("The AI, approved by {name}"),
        (Some(name), HistoryWho::Undo) => format!("{name} took it back"),
        (None, HistoryWho::You) => "You".to_string(),
        (None, HistoryWho::Ai) => "Your AI, approved by you".to_string(),
        (None, HistoryWho::Undo) => "You took it back".to_string(),
    }
}

/// The words for what happened.
fn what_words(entry: &HistoryEntry) -> String {
    match entry.what {
        HistoryWhat::Added => "Added".to_string(),
        HistoryWhat::Deleted => "Deleted".to_string(),
        HistoryWhat::Changed => {
            let named: Vec<String> = entry.changes.iter().map(change_words).collect();
            if named.is_empty() {
                match entry.others {
                    0 => "Changed".to_string(),
                    1 => "1 other value changed".to_string(),
                    count => format!("{count} other values changed"),
                }
            } else if entry.others > 0 {
                format!("{} and {} more", named.join("; "), entry.others)
            } else {
                named.join("; ")
            }
        }
    }
}

/// The words for one declared column that changed.
fn change_words(change: &HistoryChange) -> String {
    let before = cut_value(&change.before);
    let after = cut_value(&change.after);
    if change.before.is_empty() {
        if change.after.is_empty() {
            format!("{}: cleared", change.label)
        } else {
            format!("{}: set to {after}", change.label)
        }
    } else if change.after.is_empty() {
        format!("{}: cleared", change.label)
    } else {
        format!("{}: {before} to {after}", change.label)
    }
}

/// Cuts a value longer than forty characters with an ellipsis.
fn cut_value(value: &str) -> String {
    if value.chars().count() > 40 {
        let mut cut: String = value.chars().take(40).collect();
        cut.push('…');
        cut
    } else {
        value.to_string()
    }
}
