//! The row of filters above a list's column names.

use blank_core::{ColumnKind, Filter, ListColumn, ValueCount};
use blank_protocol::Values;
use blank_theme::ActiveTheme;
use blank_ui::{PickChoice, PickList, PickListEvent, TextStyles};
use gpui::{
    Context, Entity, EventEmitter, IntoElement, Render, Subscription, Window, div, prelude::*, px,
};

use crate::{actions::ListFilterEscape, store::Store};

/// The most values a column's pick-list asks for.
const VALUES_LIMIT: u32 = 50;

/// The key of the quiet last row that stands for more values than were shown.
const MORE_KEY: &str = "\u{0}more";

/// What the row of filters tells the list.
#[derive(Clone, PartialEq, Eq)]
pub enum FilterBarEvent {
    /// The person's filters were replaced; a list read follows.
    Filters(Vec<Filter>),
}

impl EventEmitter<FilterBarEvent> for FilterBar {}

/// What the row of filters is asking right now.
enum Choosing {
    /// It offers the columns to filter by.
    Add,
    /// It offers the values of one column to keep.
    Values {
        /// The column's own name.
        column: String,
        /// The column's kind.
        kind: ColumnKind,
        /// The compact pick-list of values.
        pick: Entity<PickList>,
        /// Counts the reads asked for, so an old answer is left out.
        generation: u64,
    },
}

/// The row of filters above a list's column names.
pub struct FilterBar {
    /// The list's columns, in the order the list shows them.
    columns: Vec<ListColumn>,
    /// The workspace's store, when the window has one.
    store: Option<Entity<Store>>,
    /// The list this row belongs to.
    list_id: String,
    /// The process whose rows are shown, when only one.
    scope: Option<String>,
    /// The filters chosen so far.
    filters: Vec<Filter>,
    /// What the row is asking right now.
    choosing: Choosing,
    /// The field that lists the columns to filter by.
    add_pick: Entity<PickList>,
    /// The subscription to the filter field's picks.
    _add_events: Subscription,
    /// The subscription to the open values field's events.
    _value_events: Option<Subscription>,
}

impl FilterBar {
    /// Makes the row for one list, with the columns a person may filter by.
    pub fn new(
        window: &mut Window,
        columns: &[ListColumn],
        list_id: String,
        scope: Option<String>,
        store: Option<Entity<Store>>,
        filters: Vec<Filter>,
        cx: &mut Context<Self>,
    ) -> Self {
        let choices: Vec<PickChoice> = columns
            .iter()
            .map(|column| PickChoice::new(column.name.clone(), column.name.clone()))
            .collect();
        let add_pick = cx.new(|cx| {
            PickList::new(window, cx)
                .compact()
                .with_placeholder("Add a filter")
                .with_choices(choices)
                .with_no_none()
        });
        let add_events = cx.subscribe_in(
            &add_pick,
            window,
            move |this: &mut FilterBar, pick, event: &PickListEvent, window, cx| {
                if let PickListEvent::Picked(column) = event {
                    let column = column.as_ref().map(|key| key.to_string());
                    pick.update(cx, |pick, cx| pick.set_chosen(None, cx));
                    if let Some(name) = column {
                        this.start_column(&name, window, cx);
                    }
                }
            },
        );
        Self {
            columns: columns.to_vec(),
            store,
            list_id,
            scope,
            filters,
            choosing: Choosing::Add,
            add_pick,
            _add_events: add_events,
            _value_events: None,
        }
    }

    /// Begins asking for the values of `column` to keep.
    fn start_column(&mut self, column: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(kind) = self
            .columns
            .iter()
            .find(|info| info.name == column)
            .map(|info| info.kind)
        else {
            return;
        };
        if !matches!(kind, ColumnKind::Text | ColumnKind::Flag) {
            return;
        }
        let pick = cx.new(|cx| {
            PickList::new(window, cx)
                .compact()
                .with_placeholder(column.to_string())
                .with_no_none()
                .with_loading(true)
        });
        let value_events = cx.subscribe_in(
            &pick,
            window,
            move |this: &mut FilterBar, pick, event: &PickListEvent, _window, cx| {
                if let PickListEvent::Picked(key) = event {
                    pick.update(cx, |pick, cx| pick.set_chosen(None, cx));
                    if let Some(key) = key {
                        let key = key.to_string();
                        if key != MORE_KEY {
                            this.value_picked(&key, cx);
                        }
                    }
                }
            },
        );
        self.choosing = Choosing::Values {
            column: column.to_string(),
            kind,
            pick: pick.clone(),
            generation: 1,
        };
        self._value_events = Some(value_events);
        self.load_values(None, cx);
        cx.notify();
    }

    /// Asks the workspace for the different values of the column being chosen, or shows
    /// the ones already given for a picture.
    fn load_values(&mut self, given: Option<(Vec<ValueCount>, bool)>, cx: &mut Context<Self>) {
        let Choosing::Values {
            column,
            kind,
            pick,
            generation,
            ..
        } = &mut self.choosing
        else {
            return;
        };
        let column = column.clone();
        let kind = *kind;
        let pick = pick.clone();
        let asked = match given {
            Some((values, more)) => {
                *generation += 1;
                let choices = value_choices(kind, &values, more);
                pick.update(cx, |pick, cx| {
                    pick.set_choices(choices, cx);
                    pick.set_loading(false, cx);
                });
                return;
            }
            None => self.store.as_ref().and_then(|store| {
                store.read(cx).values(
                    &self.list_id,
                    &column,
                    self.scope.as_deref(),
                    VALUES_LIMIT,
                    cx,
                )
            }),
        };
        let Some(asked) = asked else {
            pick.update(cx, |pick, cx| {
                pick.set_choices(Vec::new(), cx);
                pick.set_loading(false, cx);
            });
            return;
        };
        let generation = *generation;
        cx.spawn(async move |this, cx| {
            let result = asked.await;
            this.update(cx, |this, cx| {
                this.values_arrived(generation, kind, result, cx)
            })
            .ok();
        })
        .detach();
    }

    /// Takes the values of the column being chosen, when they are the ones asked for last.
    fn values_arrived(
        &mut self,
        generation: u64,
        kind: ColumnKind,
        result: anyhow::Result<Values>,
        cx: &mut Context<Self>,
    ) {
        let Choosing::Values {
            pick,
            generation: current,
            ..
        } = &mut self.choosing
        else {
            return;
        };
        if *current != generation {
            return;
        }
        match result {
            Ok(answer) => {
                let choices = value_choices(kind, &answer.values, answer.more);
                pick.update(cx, |pick, cx| {
                    pick.set_choices(choices, cx);
                    pick.set_loading(false, cx);
                });
            }
            Err(_) => {
                tracing::warn!("the values for a filter could not be read");
                pick.update(cx, |pick, cx| pick.set_loading(false, cx));
            }
        }
    }

    /// Adds one value from the open column to its filter.
    fn value_picked(&mut self, value: &str, cx: &mut Context<Self>) {
        let Choosing::Values { column, .. } = &self.choosing else {
            return;
        };
        let column = column.clone();
        if let Some(filter) = self
            .filters
            .iter_mut()
            .find(|filter| filter.column == column)
        {
            filter.from = None;
            filter.to = None;
            if !filter.keep.iter().any(|kept| kept == value) {
                filter.keep.push(value.to_string());
            }
        } else {
            self.filters.push(Filter {
                column,
                keep: vec![value.to_string()],
                from: None,
                to: None,
            });
        }
        cx.emit(FilterBarEvent::Filters(self.filters.clone()));
        cx.notify();
    }

    /// Esc gives up asking for a column's values and puts `Add a filter` back.
    fn on_escape(&mut self, _: &ListFilterEscape, _window: &mut Window, cx: &mut Context<Self>) {
        if !matches!(self.choosing, Choosing::Add) {
            self.choosing = Choosing::Add;
            self._value_events = None;
            cx.notify();
        }
        cx.stop_propagation();
    }
}

/// The choices a values pick-list shows: each value with its count, an empty value as
/// `Empty`, a flag as `Yes` or `No`, and a quiet last row when there are more.
fn value_choices(kind: ColumnKind, values: &[ValueCount], more: bool) -> Vec<PickChoice> {
    let mut choices: Vec<PickChoice> = values
        .iter()
        .map(|entry| {
            let shown = if entry.value.is_empty() {
                "Empty".to_string()
            } else if kind == ColumnKind::Flag && entry.value == "true" {
                "Yes".to_string()
            } else if kind == ColumnKind::Flag && entry.value == "false" {
                "No".to_string()
            } else {
                entry.value.clone()
            };
            PickChoice::new(entry.value.clone(), format!("{shown}  {}", entry.count))
        })
        .collect();
    if more {
        choices.push(PickChoice::new(
            MORE_KEY,
            "Search the list to narrow it down",
        ));
    }
    choices
}

impl Render for FilterBar {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;
        let field = match &self.choosing {
            Choosing::Add => self.add_pick.clone(),
            Choosing::Values { pick, .. } => pick.clone(),
        };
        div()
            .flex()
            .flex_none()
            .flex_wrap()
            .items_center()
            .gap(px(8.0))
            .min_h(px(40.0))
            .w_full()
            .px(px(24.0))
            .py(px(6.0))
            .border_t_1()
            .border_color(colors.hairline)
            .text_body()
            .key_context("ListFilters")
            .on_action(cx.listener(Self::on_escape))
            .child(div().w(px(200.0)).child(field))
    }
}
