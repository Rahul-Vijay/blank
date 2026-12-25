//! The guided tour shown after a first run's approval.

use blank_core::{Place, TodayItem, Workspace};
use gpui::{Bounds, Pixels, Size, point, px};

/// What one card of the tour lights up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    /// A mark in the top bar: Today is 0, then the pages, then the lists.
    Tab(usize),
    /// The one-line field at the bottom of the window.
    BarField,
    /// The plus in the bar, or its field when the plus gives no bounds.
    Plus,
    /// Nothing; the card sits in the middle of the window.
    Middle,
}

/// One card of the tour: where it points, its title and its words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TourCard {
    pub spot: Spot,
    pub title: String,
    pub words: String,
}

impl TourCard {
    /// Creates a tour card.
    pub fn new(spot: Spot, title: impl Into<String>, words: impl Into<String>) -> Self {
        Self {
            spot,
            title: title.into(),
            words: words.into(),
        }
    }

    /// The word on the card's button.
    pub fn button(&self) -> &'static str {
        match self.spot {
            Spot::Middle => "Done",
            _ => "Next",
        }
    }
}

/// Blank's own cards at the end of every tour. The first two are left out when the bar
/// is not on screen.
pub fn own_cards(bar_shown: bool) -> Vec<TourCard> {
    let mut cards = Vec::new();
    if bar_shown {
        cards.push(TourCard::new(
            Spot::BarField,
            "Change anything",
            "Ask here in your own words: a new column, a new list, a rule. Blank prepares it and waits for your yes.",
        ));
        cards.push(TourCard::new(
            Spot::Plus,
            "Your files",
            "Open any PDF, Excel or Word file with the plus, or start a new one. Blank opens and edits them here.",
        ));
    }
    cards.push(TourCard::new(
        Spot::Middle,
        "Bring your old data",
        "Is it in another app or a spreadsheet today? Ask in the bar whenever you are ready and Blank moves it in for you.",
    ));
    cards
}

/// The cards a tour starts with: the steps of the newest approved item on Today that
/// has any, for tabs in the workspace, then Blank's own.
pub fn first_run_cards(
    workspace: &Workspace,
    today: &[TodayItem],
    bar_shown: bool,
) -> Vec<TourCard> {
    let mut cards = Vec::new();
    let steps = today
        .iter()
        .rev()
        .find(|item| item.state == blank_core::ItemState::Approved && !item.tour.is_empty())
        .map(|item| item.tour.as_slice())
        .unwrap_or(&[]);
    for step in steps {
        if let Some(index) = mark_index(workspace, &step.at) {
            cards.push(TourCard::new(
                Spot::Tab(index),
                step.title.clone(),
                step.words.clone(),
            ));
        }
    }
    cards.extend(own_cards(bar_shown));
    cards
}

/// The mark in the top bar that `place` names, when the workspace has it.
fn mark_index(workspace: &Workspace, place: &Place) -> Option<usize> {
    match place {
        Place::Today => Some(0),
        Place::Page(id) => workspace
            .pages
            .iter()
            .position(|page| &page.id == id)
            .map(|index| index + 1),
        Place::List(id) => workspace
            .lists
            .iter()
            .position(|list| &list.id == id)
            .map(|index| index + 1 + workspace.pages.len()),
    }
}

/// Whether a tab's bounds are wholly inside the clipped marks row and the window.
pub fn tab_on_screen(mark: Bounds<Pixels>, row: Bounds<Pixels>, viewport: Size<Pixels>) -> bool {
    let window = Bounds::new(point(px(0.0), px(0.0)), viewport);
    inside(mark, row) && inside(mark, window)
}

fn inside(inner: Bounds<Pixels>, outer: Bounds<Pixels>) -> bool {
    inner.left() >= outer.left()
        && inner.right() <= outer.right()
        && inner.top() >= outer.top()
        && inner.bottom() <= outer.bottom()
}

#[cfg(test)]
mod tests {
    use super::*;
    use blank_core::{ItemState, ListSummary, TourStep};
    use gpui::size;

    fn list(id: &str) -> ListSummary {
        ListSummary {
            id: id.to_string(),
            name: id.to_string(),
            count: None,
            aside: None,
            scopes: Vec::new(),
            tiles: Vec::new(),
            views: Vec::new(),
        }
    }

    fn item(id: i64, state: ItemState, tour: Vec<TourStep>) -> TodayItem {
        TodayItem {
            id,
            state,
            name: String::new(),
            about: None,
            meta: String::new(),
            plan: String::new(),
            done: None,
            amount: None,
            count: None,
            approved: None,
            refused: None,
            proof: None,
            tour,
        }
    }

    #[test]
    fn cards_follow_the_newest_approved_tour_and_the_workspace() {
        let workspace = Workspace {
            pages: Vec::new(),
            lists: vec![list("leads"), list("jobs")],
            day: None,
        };
        let today = vec![
            item(
                1,
                ItemState::Approved,
                vec![TourStep {
                    at: Place::List("leads".to_string()),
                    title: "Old".to_string(),
                    words: "Old words".to_string(),
                }],
            ),
            item(
                2,
                ItemState::Waiting,
                vec![TourStep {
                    at: Place::List("jobs".to_string()),
                    title: "Waiting".to_string(),
                    words: "Waiting words".to_string(),
                }],
            ),
            item(
                3,
                ItemState::Approved,
                vec![
                    TourStep {
                        at: Place::List("jobs".to_string()),
                        title: "Jobs".to_string(),
                        words: "Jobs words".to_string(),
                    },
                    TourStep {
                        at: Place::List("gone".to_string()),
                        title: "Gone".to_string(),
                        words: "Gone words".to_string(),
                    },
                ],
            ),
        ];
        let cards = first_run_cards(&workspace, &today, true);
        assert_eq!(cards.len(), 4);
        assert_eq!(cards[0].spot, Spot::Tab(2));
        assert_eq!(cards[0].title, "Jobs");
        assert_eq!(cards[1].spot, Spot::BarField);
        assert_eq!(cards[3].spot, Spot::Middle);
        assert_eq!(cards[3].button(), "Done");
    }

    #[test]
    fn a_tab_is_kept_only_when_whole_inside_the_row_and_window() {
        let row = Bounds::new(point(px(0.0), px(0.0)), size(px(300.0), px(40.0)));
        let viewport = size(px(400.0), px(300.0));
        let whole = Bounds::new(point(px(100.0), px(0.0)), size(px(80.0), px(40.0)));
        let cut = Bounds::new(point(px(250.0), px(0.0)), size(px(80.0), px(40.0)));
        assert!(tab_on_screen(whole, row, viewport));
        assert!(!tab_on_screen(cut, row, viewport));
    }
}
