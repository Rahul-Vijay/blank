//! A list's timeline: its rows as bars under the heading of days.

use blank_core::TimelinePage;
use gpui::{AnyElement, Context, Entity, Subscription, div, prelude::*, px};

use crate::timeline_view::{TimelineBar, TimelineEvent, TimelineView};

use super::{ListEvent, ListView, PAGE_EDGE, ROW_EDGE};

/// The timeline view showing a list's timeline, and the subscription to what it tells
/// the list.
struct TimelineEntry {
    view: Entity<TimelineView>,
    _events: Subscription,
}

/// What a list keeps for its timeline.
#[derive(Default)]
pub(super) struct TimelineState {
    /// The rows read for the current stretch, with all pages loaded so far.
    pub(super) page: Option<TimelinePage>,
    /// The timeline view, once it has been drawn.
    view: Option<TimelineEntry>,
    /// Why the timeline's rows could not be read, when they could not.
    pub(super) problem: Option<String>,
    /// Whether the view has been given its first bars.
    placed: bool,
}

impl TimelineState {
    /// Forgets the timeline shown while another list is opened.
    pub(super) fn clear(&mut self) {
        self.page = None;
        self.view = None;
        self.problem = None;
        self.placed = false;
    }
}

/// A timeline's rows as the timeline view draws them.
fn timeline_bars(page: &TimelinePage) -> Vec<TimelineBar> {
    page.rows
        .iter()
        .map(|row| TimelineBar {
            row: row.row_key.clone(),
            id: row.id.clone(),
            name: row.name.clone(),
            detail: row.detail.clone(),
            start: row.start.clone(),
            end: row.end.clone(),
            after: row.after.clone(),
            opens: row.opens.clone(),
        })
        .collect()
}

impl ListView {
    /// The timeline rows that were read last, when the list declares a timeline.
    pub fn timeline_page(&self) -> Option<&TimelinePage> {
        self.views.timeline.page.as_ref()
    }

    /// Shows the timeline rows read for this list.
    pub fn show_timeline(&mut self, page: TimelinePage, cx: &mut Context<Self>) {
        self.views.timeline.page = Some(page);
        self.views.timeline.problem = None;
        if self.views.timeline.view.is_some() {
            self.apply_timeline_to_view(cx);
        }
        cx.notify();
    }

    /// Says why the timeline's rows could not be read, without dropping the list's rows.
    pub fn fail_timeline(&mut self, reason: impl Into<String>, cx: &mut Context<Self>) {
        self.views.timeline.problem = Some(reason.into());
        self.views.timeline.page = None;
        if let Some(entry) = self.views.timeline.view.as_ref() {
            let view = entry.view.clone();
            view.update(cx, |view, cx| {
                view.set_bars(&[], cx);
                view.set_more(None, cx);
            });
        }
        cx.notify();
    }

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
        if self.views.timeline.page.is_some() {
            self.apply_timeline_to_view(cx);
        }
        view
    }

    /// Gives the timeline view the rows of the page read last.
    fn apply_timeline_to_view(&mut self, cx: &mut Context<Self>) {
        let Some(view) = self
            .views
            .timeline
            .view
            .as_ref()
            .map(|entry| entry.view.clone())
        else {
            return;
        };
        let Some(page) = self.views.timeline.page.clone() else {
            return;
        };
        let bars = timeline_bars(&page);
        let placed = self.views.timeline.placed;
        view.update(cx, |view, cx| {
            if placed {
                view.set_bars(&bars, cx);
            } else {
                view.show(&bars, cx);
            }
        });
        self.views.timeline.placed = true;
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
        if let Some(problem) = self.views.timeline.problem.clone() {
            return super::list_views::read_failure(problem, cx);
        }
        let can_add = self
            .page
            .as_ref()
            .and_then(|page| page.edit.as_ref())
            .is_some_and(|edit| edit.can_add);
        let mut body = div().flex().flex_col().flex_1().min_h_0();
        if let Some(form) = self.form.clone() {
            body = body.child(
                div()
                    .flex_none()
                    .mx(px(PAGE_EDGE - 6.0))
                    .mt(px(8.0))
                    .mb(px(7.0))
                    .child(form),
            );
        }
        let view = self.ensure_timeline_view(cx);
        body = body.child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .px(px(ROW_EDGE))
                .pb(px(8.0))
                .child(div().flex().flex_col().flex_1().min_h_0().child(view)),
        );
        if can_add && self.form.is_none() {
            body = body.child(self.board_new_row(cx));
        }
        body.into_any_element()
    }
}
