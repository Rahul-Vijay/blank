//! The guided tour shown after a first run's approval.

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
