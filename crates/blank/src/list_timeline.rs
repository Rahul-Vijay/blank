//! A list's timeline: its rows as bars under the heading of days.

use gpui::{AnyElement, Context, Entity, Subscription, div, prelude::*, px};

use crate::timeline_view::{TimelineEvent, TimelineView};

use super::{ListEvent, ListView, ROW_EDGE};

/// The timeline view showing a list's timeline, and the subscription to what it tells
/// the list.
struct TimelineEntry {
    view: Entity<TimelineView>,
    _events: Subscription,
}

/// What a list keeps for its timeline.
#[derive(Default)]
pub(super) struct TimelineState {
    /// The timeline view, once it has been drawn.
    view: Option<TimelineEntry>,
}

impl TimelineState {
    /// Forgets the timeline shown while another list is opened.
    pub(super) fn clear(&mut self) {
        self.view = None;
    }
}

impl ListView {
    /// The timeline view, made the first time the timeline is drawn.
    fn ensure_timeline_view(&mut self, cx: &mut Context<Self>) -> Entity<TimelineView> {
        if let Some(entry) = self.views.timeline.view.as_ref() {
            return entry.view.clone();
        }
        let heading = self.timeline_name_heading();
        let today = self.calendar_today(cx).unwrap_or_default();
        let view = cx.new(|cx| TimelineView::new(&today, &heading, cx));
        let events = cx.subscribe(
            &view,
            |this: &mut ListView, _, event: &TimelineEvent, cx| {
                this.timeline_event(event, cx);
            },
        );
        self.views.timeline.view = Some(TimelineEntry {
            view: view.clone(),
            _events: events,
        });
        view
    }

    /// The name of the column the timeline takes its names from.
    fn timeline_name_heading(&self) -> String {
        let Some(page) = self.page.as_ref() else {
            return String::new();
        };
        let Some(timeline) = page.views.timeline.as_ref() else {
            return String::new();
        };
        match timeline.name.as_deref() {
            Some(name) => page
                .columns
                .iter()
                .find(|column| column.name == name)
                .map_or_else(|| name.to_string(), |column| column.name.clone()),
            None => page
                .columns
                .first()
                .map(|column| column.name.clone())
                .unwrap_or_default(),
        }
    }

    /// Takes what the timeline tells the list.
    fn timeline_event(&mut self, event: &TimelineEvent, cx: &mut Context<Self>) {
        if let TimelineEvent::Opened(at) = event {
            cx.emit(ListEvent::Opened(at.clone()));
        }
    }

    /// The timeline in place of the rows and the column names.
    pub(super) fn render_timeline_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let view = self.ensure_timeline_view(cx);
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .px(px(ROW_EDGE))
            .pb(px(8.0))
            .child(div().flex().flex_col().flex_1().min_h_0().child(view))
            .into_any_element()
    }
}
