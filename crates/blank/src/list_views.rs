//! A list's switch between its rows and its board, and the board itself.

use blank_core::{BoardPage, ListViewKind};
use blank_ui::{PickChoice, Segmented, SegmentedEvent, ToastTone, icons};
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
    /// Counts view clicks so late answers for older clicks are ignored.
    view_saves: u64,
    /// The rows of the list's board, when it declares one.
    board: Option<BoardPage>,
}

impl ListViewState {
    /// Forgets the view shown while another list is opened.
    pub(super) fn clear(&mut self) {
        self.view_override = None;
        self.view_saves = self.view_saves.wrapping_add(1);
        self.board = None;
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

    /// A page has arrived: once it carries the clicked view, the override is done.
    pub(super) fn sync_views_after_show(&mut self) {
        let Some(target) = self.views.view_override else {
            return;
        };
        let Some(page) = self.page.as_ref() else {
            self.views.view_override = None;
            return;
        };
        let drawable = match target {
            ListViewKind::List => true,
            ListViewKind::Board => page.views.board.is_some(),
            ListViewKind::Calendar => false,
        };
        if page.look.view == target || !drawable {
            self.views.view_override = None;
        }
    }

    /// The rows of the list's board that were read last, when the list declares a board.
    pub fn board_page(&self) -> Option<&BoardPage> {
        self.views.board.as_ref()
    }

    /// Shows the board rows read for this list.
    pub fn show_board(&mut self, board: BoardPage, cx: &mut Context<Self>) {
        self.views.board = Some(board);
        cx.notify();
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

    /// Shows `view` at once and saves it as the list's chosen view.
    fn choose_view(&mut self, view: ListViewKind, cx: &mut Context<Self>) {
        if !self.has_board() || key_of_view(view).is_none() || self.shown_view() == view {
            return;
        }
        let Some(list) = self.list_id.clone() else {
            return;
        };
        let Some(mut look) = self.page.as_ref().map(|page| page.look.clone()) else {
            return;
        };
        look.view = view;
        self.views.view_override = Some(view);
        self.views.view_saves = self.views.view_saves.wrapping_add(1);
        let attempt = self.views.view_saves;
        cx.emit(ListNotice::ViewChanged);
        cx.notify();
        let asked = self
            .store
            .as_ref()
            .and_then(|store| store.read(cx).arrange(&list, look, cx));
        let Some(asked) = asked else {
            self.revert_view(
                "Blank could not save this. Nothing was changed.".to_string(),
                cx,
            );
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = asked.await;
            this.update(cx, |this, cx| {
                this.view_save_finished(&list, attempt, result, cx)
            })
            .ok();
        })
        .detach();
    }

    /// Takes how saving a chosen view went. A refusal or failure goes back to the saved view.
    fn view_save_finished(
        &mut self,
        list: &str,
        attempt: u64,
        result: anyhow::Result<blank_protocol::Arranged>,
        cx: &mut Context<Self>,
    ) {
        if self.list_id.as_deref() != Some(list) || self.views.view_saves != attempt {
            return;
        }
        match result {
            Ok(arranged) if arranged.done => {
                tracing::info!(list, "a list's view was chosen");
            }
            Ok(arranged) => {
                tracing::info!(list, "a list's view choice was refused");
                let words = arranged.refusal.unwrap_or_else(|| {
                    "This could not be saved, and nothing was changed.".to_string()
                });
                self.revert_view(words, cx);
            }
            Err(_) => {
                tracing::warn!(list, "a list's view choice did not go through");
                self.revert_view(
                    "Blank could not save this. Nothing was changed.".to_string(),
                    cx,
                );
            }
        }
    }

    /// Puts the saved view back on screen and shows why the choice was not saved.
    fn revert_view(&mut self, words: String, cx: &mut Context<Self>) {
        self.views.view_override = None;
        cx.emit(ListNotice::ViewChanged);
        self.tell(words, ToastTone::Bad, None, cx);
        cx.notify();
    }
}
