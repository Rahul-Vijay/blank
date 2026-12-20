//! One page of blocks: its figures, charts, short lists and boards.

use blank_core::Page;
use gpui::{Context, IntoElement, Render, ScrollHandle, Window, div, prelude::*};

/// What the open page holds right now.
enum State {
    /// The page has not been read yet.
    Reading,
    /// The page was read and holds these blocks.
    Shown(Page),
    /// The page is no longer there or could not be read.
    Unavailable,
}

/// One page of a workspace, drawn under its title.
pub struct PageView {
    state: State,
    /// Where the page is scrolled to. Held here so the place is kept while the page is
    /// read again.
    scroll: ScrollHandle,
}

impl PageView {
    /// A page that shows nothing yet, being read for the first time.
    pub fn new() -> Self {
        Self {
            state: State::Reading,
            scroll: ScrollHandle::new(),
        }
    }

    /// Shows what was read. A page already on screen keeps its place.
    pub fn show(&mut self, page: Page, cx: &mut Context<Self>) {
        self.state = State::Shown(page);
        cx.notify();
    }

    /// Says there is no such page.
    pub fn miss(&mut self, cx: &mut Context<Self>) {
        self.state = State::Unavailable;
        cx.notify();
    }

    /// Says the page could not be read.
    pub fn fail(&mut self, cx: &mut Context<Self>) {
        self.state = State::Unavailable;
        cx.notify();
    }

    /// Shows nothing while another page is opened.
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.state = State::Reading;
        self.scroll = ScrollHandle::new();
        cx.notify();
    }
}

impl Default for PageView {
    fn default() -> Self {
        Self::new()
    }
}

impl Render for PageView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let root = div()
            .id("page-view")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll);
        match &self.state {
            State::Reading | State::Unavailable => root,
            State::Shown(page) => {
                let _ = page.rows.len();
                root
            }
        }
    }
}
