//! The row of filters above a list's column names.

use blank_core::ListColumn;
use blank_theme::ActiveTheme;
use blank_ui::{PickChoice, PickList, PickListEvent, TextStyles};
use gpui::{Context, Entity, IntoElement, Render, Subscription, Window, div, prelude::*, px};

/// What the row of filters tells the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FilterBarEvent {
    /// The person's filters were replaced; a list read follows.
    FiltersChanged,
}

/// The row of filters above a list's column names.
pub struct FilterBar {
    /// The field that lists the columns to filter by.
    add_pick: Entity<PickList>,
    /// The subscription to the filter field's picks.
    _events: Subscription,
}

impl FilterBar {
    /// Makes the row for one list, with the columns a person may filter by.
    pub fn new(window: &mut Window, columns: &[ListColumn], cx: &mut Context<Self>) -> Self {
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
        let events = cx.subscribe(
            &add_pick,
            move |_this: &mut FilterBar, pick, event: &PickListEvent, cx| {
                if let PickListEvent::Picked(_) = event {
                    pick.update(cx, |pick, cx| pick.set_chosen(None, cx));
                }
            },
        );
        Self {
            add_pick,
            _events: events,
        }
    }
}

impl Render for FilterBar {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;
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
            .child(div().w(px(200.0)).child(self.add_pick.clone()))
    }
}
