//! A list's switch between its rows and its board, and the board itself.

use blank_core::ListViewKind;
use blank_ui::{PickChoice, Segmented, SegmentedEvent, icons};
use gpui::{AnyElement, Context, Entity, SharedString, Subscription, Window, prelude::*};

use super::{ListNotice, ListView};

/// How narrow a window is before the switch shows only its icons.
const NARROW_VIEW_WIDTH: f32 = 1000.0;

/// What a list keeps for its switch and its board.
#[derive(Default)]
pub(super) struct ListViewState {
    /// The switch between the list and its board, once the list has a board.
    switch: Option<Entity<Segmented>>,
    /// Keeps the switch's picked events connected.
    switch_events: Option<Subscription>,
    /// The view the person just clicked, shown until the saved page arrives.
    view_override: Option<ListViewKind>,
}

impl ListViewState {
    /// Forgets the view shown while another list is opened.
    pub(super) fn clear(&mut self) {
        self.view_override = None;
    }
}

/// The choices the switch offers: the list and its board.
fn view_choices() -> Vec<PickChoice> {
    vec![
        PickChoice::new("list", "List"),
        PickChoice::new("board", "Board"),
    ]
}

/// The view a switch choice's key names.
fn view_of_key(key: &str) -> ListViewKind {
    match key {
        "board" => ListViewKind::Board,
        _ => ListViewKind::List,
    }
}

/// The key a view the switch can show, or `None` when it does not offer it.
fn key_of_view(view: ListViewKind) -> Option<&'static str> {
    match view {
        ListViewKind::List => Some("list"),
        ListViewKind::Board => Some("board"),
        ListViewKind::Calendar => None,
    }
}

impl ListView {
    /// Whether the list declares a board.
    fn has_board(&self) -> bool {
        self.page
            .as_ref()
            .is_some_and(|page| page.views.board.is_some())
    }

    /// The view shown: the one clicked or saved, with any view not drawn treated as list.
    fn shown_view(&self) -> ListViewKind {
        let Some(page) = self.page.as_ref() else {
            return ListViewKind::List;
        };
        match self.views.view_override.unwrap_or(page.look.view) {
            ListViewKind::List => ListViewKind::List,
            ListViewKind::Board if page.views.board.is_some() => ListViewKind::Board,
            _ => ListViewKind::List,
        }
    }

    /// The switch between the list and its board, when the list declares a board.
    pub(crate) fn views_switch(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.has_board() {
            return None;
        }
        let switch = if let Some(switch) = self.views.switch.clone() {
            switch
        } else {
            let switch = cx.new(|cx| {
                Segmented::new(cx)
                    .with_choices(view_choices())
                    .with_icon("list", icons::LIST)
                    .with_icon("board", icons::KANBAN)
            });
            let events = cx.subscribe(
                &switch,
                |this: &mut ListView, _, event: &SegmentedEvent, cx| {
                    let SegmentedEvent::Picked(key) = event;
                    this.choose_view(view_of_key(key), cx);
                },
            );
            self.views.switch = Some(switch.clone());
            self.views.switch_events = Some(events);
            switch
        };
        let narrow = f32::from(window.viewport_size().width) < NARROW_VIEW_WIDTH;
        let chosen = key_of_view(self.shown_view());
        switch.update(cx, |switch, cx| {
            switch.set_icon_only(narrow, cx);
            switch.set_chosen(chosen.map(SharedString::from), cx);
        });
        Some(switch.into_any_element())
    }

    /// Shows `view` at once for the person who clicked it.
    fn choose_view(&mut self, view: ListViewKind, cx: &mut Context<Self>) {
        if !self.has_board() || key_of_view(view).is_none() || self.shown_view() == view {
            return;
        }
        self.views.view_override = Some(view);
        cx.emit(ListNotice::ViewChanged);
        cx.notify();
    }
}
