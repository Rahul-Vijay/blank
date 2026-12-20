//! The history section at the end of a sheet: what happened to the thing, who did it and
//! when, newest first.

use std::cell::RefCell;
use std::collections::HashMap;

use blank_core::{
    History, HistoryChange, HistoryEntry, HistoryWhat, HistoryWho, Origin, RowRef, Sheet, SheetRef,
};
use blank_theme::{ActiveTheme, ThemeColors};
use blank_ui::TextStyles;
use gpui::{Context, Div, Entity, EntityId, Stateful, Window, div, prelude::*, px};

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
    Ready { entries: Vec<HistoryEntry> },
    Failed,
}

/// What the history section of one sheet view holds. It lives beside the view, keyed by
/// its entity id, so the sheet view itself only draws the section after its Memory.
struct SheetHistory {
    /// Which read this state belongs to. An answer for an older read is dropped.
    epoch: u64,
    load: Load,
}

/// What the section draws, left to right.
enum Section {
    Failed,
    Ready(Vec<HistoryEntry>),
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
    let epoch = HISTORIES.with(|histories| {
        let mut map = histories.borrow_mut();
        let epoch = map.get(&id).map_or(1, |state| state.epoch.wrapping_add(1));
        map.insert(
            id,
            SheetHistory {
                epoch,
                load: Load::Reading,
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
            },
            None => Load::Failed,
        };
        true
    });
    if updated {
        cx.notify();
    }
}

/// Draws the history section after the sheet's Memory, when the sheet has a row and its
/// history has answered.
pub(crate) fn section(
    body: Stateful<Div>,
    sheet: &Sheet,
    _window: &mut Window,
    cx: &mut Context<SheetView>,
) -> Stateful<Div> {
    if sheet.row.is_none() {
        return body;
    }
    let id = cx.entity_id();
    let snapshot = HISTORIES.with(|histories| {
        let map = histories.borrow();
        let state = map.get(&id)?;
        match &state.load {
            Load::Reading => None,
            Load::Failed => Some(Section::Failed),
            Load::Ready { entries } => Some(Section::Ready(entries.clone())),
        }
    });
    let Some(snapshot) = snapshot else {
        return body;
    };
    let colors = cx.theme().colors;
    let mut body = body.child(heading(colors));
    match snapshot {
        Section::Failed => body.child(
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
        Section::Ready(entries) if entries.is_empty() => body.child(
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
        Section::Ready(entries) => {
            for entry in entries {
                body = body.child(entry_row(&entry, colors));
            }
            body
        }
    }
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

/// One history line: when, who and what.
fn entry_row(entry: &HistoryEntry, colors: ThemeColors) -> Div {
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
        .child(
            div()
                .flex_none()
                .w(px(128.0))
                .text_color(colors.ink_3)
                .child(entry.at.clone()),
        )
        .child(
            div()
                .flex_none()
                .w(px(200.0))
                .text_color(colors.ink_3)
                .child(who_words(entry.who)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_color(colors.ink_2)
                .child(what_words(entry)),
        )
}

/// The words for who did it.
fn who_words(who: HistoryWho) -> &'static str {
    match who {
        HistoryWho::You => "You",
        HistoryWho::Ai => "Your AI, approved by you",
        HistoryWho::Undo => "You took it back",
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
