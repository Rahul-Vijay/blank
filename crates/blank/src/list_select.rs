//! Rows a person ticked in a list: kept by their keys, the changes one call makes for
//! them, and the quiet line shown above the column names while any are ticked.

use std::time::Duration;

use blank_core::{FieldKind, FieldSpec, Json, JsonMap, Origin};
use blank_protocol::Options;
use blank_theme::ActiveTheme;
use blank_ui::{Button, PickChoice, PickList, PickListEvent, TextStyles};
use gpui::{
    Context, Entity, EventEmitter, IntoElement, Render, Subscription, Window, div, prelude::*, px,
};

use crate::{list_form::LinkFeed, store::Store};

/// How long after the last change to a link's search line its rows are read again.
const LINK_DEBOUNCE: Duration = Duration::from_millis(200);

/// The most rows a link offers at once.
const LINK_LIMIT: u32 = 50;

/// What the selection line tells the list.
#[derive(Clone, PartialEq, Eq)]
pub enum SelectionEvent {
    /// The person set one column to one value on every ticked row.
    Set { column: String, value: Json },
    /// The person asked to delete every ticked row.
    Delete,
    /// Esc was pressed in a closed pick-list, so the nearest thing gives way.
    Dismiss,
}

impl EventEmitter<SelectionEvent> for SelectionBar {}

/// Where a selection line's changes are sent.
pub struct SelectionTarget {
    /// The list this line names as the origin.
    pub origin: Origin,
    /// The table the ticked rows belong to.
    pub table: String,
    /// The workspace's store, when the window has one.
    pub store: Option<Entity<Store>>,
}

/// One column a person can set on every ticked row.
struct SelectionField {
    /// What setting it writes.
    spec: FieldSpec,
    /// The pick-list of values.
    pick: Entity<PickList>,
    /// Where a link's rows stand.
    feed: LinkFeed,
    /// The subscription to the pick-list's events.
    _events: Vec<Subscription>,
}

/// The quiet line above a list's column names while rows are ticked.
pub struct SelectionBar {
    /// How many rows are ticked.
    count: usize,
    /// Whether Delete stands at the right end.
    can_delete: bool,
    /// The table the ticked rows belong to.
    table: String,
    /// The list this line names as the origin of its changes.
    origin: Origin,
    /// The workspace's store, when the window has one.
    store: Option<Entity<Store>>,
    /// The columns a person can set, in the columns' order.
    fields: Vec<SelectionField>,
}

impl SelectionBar {
    /// Makes the line for `count` ticked rows, offering Delete when `can_delete` is true
    /// and a pick-list for each column of `fields`.
    pub fn new(
        window: &mut Window,
        count: usize,
        can_delete: bool,
        fields: Vec<(String, FieldSpec)>,
        target: SelectionTarget,
        cx: &mut Context<Self>,
    ) -> Self {
        let SelectionTarget {
            origin,
            table,
            store,
        } = target;
        let mut built = Vec::with_capacity(fields.len());
        for (index, (label, spec)) in fields.into_iter().enumerate() {
            let placeholder = format!("Set {}", label.to_lowercase());
            let required = spec.required;
            let choices = match spec.kind {
                FieldKind::Flag => vec![
                    PickChoice::new("true", "Yes"),
                    PickChoice::new("false", "No"),
                ],
                _ => spec
                    .choices
                    .iter()
                    .map(|choice| PickChoice::new(choice.clone(), choice.clone()))
                    .collect(),
            };
            let link = spec.kind == FieldKind::Link;
            let pick = cx.new(|cx| {
                let mut pick = PickList::new(window, cx)
                    .compact()
                    .with_placeholder(placeholder)
                    .with_choices(choices);
                if link {
                    pick = pick.with_search(true);
                }
                if spec.kind == FieldKind::Flag || required {
                    pick = pick.with_no_none();
                }
                pick
            });
            let mut events = Vec::new();
            let picked = pick.clone();
            events.push(cx.subscribe_in(
                &pick,
                window,
                move |this: &mut SelectionBar, _, event: &PickListEvent, window, cx| match event {
                    PickListEvent::Picked(key) => {
                        this.picked(index, key.as_deref(), window, cx);
                    }
                    PickListEvent::SearchChanged(text) => {
                        this.search_changed(index, text, cx);
                    }
                    PickListEvent::Closed => {}
                },
            ));
            if link {
                events.push(cx.observe(&pick, move |this: &mut SelectionBar, _, cx| {
                    let open = picked.read(cx).is_open();
                    this.link_open_changed(index, open, cx);
                }));
            }
            built.push(SelectionField {
                spec,
                pick,
                feed: LinkFeed::default(),
                _events: events,
            });
        }
        Self {
            count,
            can_delete,
            table,
            origin,
            store,
            fields: built,
        }
    }

    /// How many rows the line says are ticked.
    pub fn count(&self) -> usize {
        self.count
    }

    /// Esc in a closed pick-list is passed up to the list, which clears the selection.
    fn on_closed_pick_escape(
        &mut self,
        _: &blank_ui::pick_list::PickListEscape,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.emit(SelectionEvent::Dismiss);
        cx.stop_propagation();
    }

    /// Shows a new count of ticked rows.
    pub fn set_count(&mut self, count: usize, cx: &mut Context<Self>) {
        if self.count != count {
            self.count = count;
            cx.notify();
        }
    }

    /// Takes a pick on one column's pick-list.
    fn picked(
        &mut self,
        index: usize,
        key: Option<&str>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(field) = self.fields.get_mut(index) else {
            return;
        };
        let value = match field.spec.kind {
            FieldKind::Flag => match key {
                Some("true") => Json::Bool(true),
                Some("false") => Json::Bool(false),
                _ => return,
            },
            FieldKind::Choice => match key {
                Some(choice) => Json::String(choice.to_string()),
                None => Json::Null,
            },
            FieldKind::Link => {
                field.feed.choose(key);
                match key {
                    Some(_) => field.feed.chosen.clone().unwrap_or(Json::Null),
                    None => Json::Null,
                }
            }
            _ => return,
        };
        let column = field.spec.column.clone();
        cx.emit(SelectionEvent::Set { column, value });
    }

    /// Notes that a link's open state changed, reading its rows when it opens.
    fn link_open_changed(&mut self, index: usize, open: bool, cx: &mut Context<Self>) {
        let Some(field) = self.fields.get_mut(index) else {
            return;
        };
        if field.feed.open == open {
            return;
        }
        field.feed.open = open;
        if open {
            self.load_options(index, None, cx);
        }
    }

    /// Notes a change to a link's search line and schedules a new read after 200 ms.
    fn search_changed(&mut self, index: usize, text: &str, cx: &mut Context<Self>) {
        if let Some(field) = self.fields.get_mut(index)
            && field.spec.kind == FieldKind::Link
        {
            field.feed.search_text = text.to_string();
        } else {
            return;
        }
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(LINK_DEBOUNCE).await;
            this.update(cx, |this, cx| {
                let search = match this.fields.get(index) {
                    Some(field)
                        if field.spec.kind == FieldKind::Link
                            && !field.feed.search_text.is_empty() =>
                    {
                        Some(field.feed.search_text.clone())
                    }
                    _ => None,
                };
                this.load_options(index, search, cx);
            })
            .ok();
        });
        if let Some(field) = self.fields.get_mut(index) {
            field.feed.debounce = Some(task);
        }
    }

    /// Asks the workspace for the rows a link column can point at.
    fn load_options(&mut self, index: usize, search: Option<String>, cx: &mut Context<Self>) {
        let Some(field) = self.fields.get_mut(index) else {
            return;
        };
        let SelectionField {
            spec, pick, feed, ..
        } = field;
        if spec.kind != FieldKind::Link {
            return;
        }
        feed.generation += 1;
        let generation = feed.generation;
        let pick = pick.clone();
        let column = spec.column.clone();
        let store = self.store.clone();
        let origin = self.origin.clone();
        let table = self.table.clone();
        pick.update(cx, |pick, cx| pick.set_loading(true, cx));
        let asked = store.as_ref().and_then(|store| {
            store
                .read(cx)
                .options(origin, table, column, search, LINK_LIMIT, cx)
        });
        let Some(asked) = asked else {
            self.options_arrived(
                index,
                generation,
                Ok(Options {
                    options: Vec::new(),
                    more: false,
                }),
                cx,
            );
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = asked.await;
            this.update(cx, |this, cx| {
                this.options_arrived(index, generation, result, cx);
            })
            .ok();
        })
        .detach();
    }

    /// Takes the rows a link column can point at, when they are the ones asked for last.
    fn options_arrived(
        &mut self,
        index: usize,
        generation: u64,
        result: anyhow::Result<Options>,
        cx: &mut Context<Self>,
    ) {
        let Some(field) = self.fields.get_mut(index) else {
            return;
        };
        if field.feed.generation != generation {
            return;
        }
        let pick = field.pick.clone();
        match result {
            Ok(options) => {
                let Options { options, .. } = options;
                field.feed.choices = options;
                let choices = field.feed.pick_choices();
                pick.update(cx, |pick, cx| {
                    pick.set_choices(choices, cx);
                    pick.set_loading(false, cx);
                });
            }
            Err(_) => {
                tracing::warn!(field = index, "the choices for a link could not be read");
                pick.update(cx, |pick, cx| pick.set_loading(false, cx));
            }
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

/// One update change for each of `keys`, setting `column` to `value` in the list's `table`.
pub(crate) fn set_changes(table: &str, column: &str, value: &Json, keys: &[Json]) -> Vec<Json> {
    keys.iter()
        .map(|key| {
            let mut set = JsonMap::new();
            set.insert(column.to_string(), value.clone());
            let mut change = JsonMap::new();
            change.insert("op".to_string(), Json::String("update".to_string()));
            change.insert("table".to_string(), Json::String(table.to_string()));
            change.insert("key".to_string(), key.clone());
            change.insert("set".to_string(), Json::Object(set));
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
            .mx(px(16.0))
            .h(px(44.0))
            .pl(px(10.0))
            .pr(px(8.0))
            .bg(colors.band)
            .border_t_1()
            .border_b_1()
            .border_color(colors.edge)
            .text_body()
            .text_color(colors.ink)
            .on_action(cx.listener(Self::on_closed_pick_escape))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_none()
                            .text_strong()
                            .text_color(colors.ink)
                            .child(selected_words(self.count)),
                    )
                    .children(self.fields.iter().map(|field| {
                        let words = format!("Set {}", field.spec.column.to_lowercase());
                        let width = (words.chars().count() as f32 * 6.5 + 52.0).clamp(104.0, 240.0);
                        div().flex_none().w(px(width)).child(field.pick.clone())
                    })),
            )
            .when(self.can_delete, |this| {
                this.child(
                    Button::new("list-selection-delete", "Delete")
                        .danger()
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(SelectionEvent::Delete))),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use blank_core::parse_json;

    use super::*;

    fn json(text: &str) -> Json {
        parse_json(text).expect("JSON text")
    }

    #[test]
    fn selection_stays_right_when_the_list_is_read_again() {
        let first = json(r#"{"id": 1}"#);
        let second = json(r#"{"id": 2}"#);
        let third = json(r#"{"id": 3}"#);
        let mut selected = Vec::new();
        set_held(&mut selected, second.clone(), true);
        set_held(&mut selected, third.clone(), true);
        assert!(holds(&selected, &second));
        assert!(!holds(&selected, &first));

        // The rows arrive in a different order; the ticked rows stay ticked by key.
        prune(
            &mut selected,
            &[third.clone(), first.clone(), second.clone()],
        );
        assert_eq!(selected, vec![second.clone(), third.clone()]);

        // One ticked row is gone; only the other stays ticked.
        prune(&mut selected, &[first.clone(), second.clone()]);
        assert_eq!(selected, vec![second]);
    }

    #[test]
    fn one_call_holds_one_change_for_every_ticked_row() {
        let keys = vec![json(r#"{"id": 4}"#), json(r#"{"id": 9}"#)];
        let deletes = delete_changes("tasks", &keys);
        assert_eq!(deletes.len(), 2);
        assert_eq!(deletes[0]["op"], "delete");
        assert_eq!(deletes[0]["table"], "tasks");
        assert_eq!(deletes[0]["key"], keys[0]);
        assert_eq!(deletes[1]["key"], keys[1]);

        let updates = set_changes(
            "tasks",
            "priority",
            &Json::String("High".to_string()),
            &keys,
        );
        assert_eq!(updates.len(), 2);
        assert_eq!(updates[0]["op"], "update");
        assert_eq!(updates[0]["table"], "tasks");
        assert_eq!(updates[0]["key"], keys[0]);
        assert_eq!(updates[0]["set"], json(r#"{"priority": "High"}"#));
        assert_eq!(updates[1]["set"], json(r#"{"priority": "High"}"#));
    }
}
