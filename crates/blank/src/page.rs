//! One page of blocks: its figures, charts, short lists and boards.

use blank_core::{Block, Page, Tone};
use blank_ui::{NumberTile, TileTone};
use gpui::{AnyElement, Context, IntoElement, Render, ScrollHandle, Window, div, prelude::*, px};

/// The space between two rows and between two blocks of a row.
const GAP: f32 = 16.0;
/// The space above the first row of a page.
const TOP: f32 = 8.0;
/// The space at each side of a page.
const SIDE: f32 = 24.0;
/// The space under the last row of a page.
const BOTTOM: f32 = 24.0;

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

/// One block, as wide as the others of its row and as tall as the tallest of them.
fn block_cell(block: &Block, index: usize, _cx: &mut Context<PageView>) -> AnyElement {
    match block {
        Block::Number {
            label,
            value,
            note,
            tone,
            ..
        } => {
            let mut tile = NumberTile::new(("page-number", index), label.clone(), value.clone());
            if let Some(note) = note {
                tile = tile.note(note.clone());
            }
            if let Some(tone) = tone {
                tile = tile.tone(match tone {
                    Tone::Good => TileTone::Good,
                    Tone::Bad => TileTone::Bad,
                });
            }
            div()
                .flex()
                .flex_row()
                .items_stretch()
                .flex_1()
                .min_w_0()
                .child(tile)
                .into_any_element()
        }
        _ => div().flex_1().min_w_0().into_any_element(),
    }
}

impl Render for PageView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
                if page.rows.is_empty() {
                    return root;
                }
                let mut rows = Vec::new();
                let mut index = 0usize;
                for row in &page.rows {
                    let mut line = div().flex().flex_row().items_stretch().gap(px(GAP));
                    for block in row {
                        line = line.child(block_cell(block, index, cx));
                        index += 1;
                    }
                    rows.push(line);
                }
                root.child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_none()
                        .pt(px(TOP))
                        .px(px(SIDE))
                        .pb(px(BOTTOM))
                        .gap(px(GAP))
                        .children(rows),
                )
            }
        }
    }
}
