//! What a person has chosen in each list: its sort, its search text and its filters.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
};

use blank_core::{Filter, ListQuery, SortBy};

/// What a person chose in one list while the window is open. It has no `Debug`, so that a
/// search text or a filter's values are never printed by accident.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct ListChoices {
    /// How the rows are ordered, when the person chose an order.
    pub(crate) sort: Option<SortBy>,
    /// What the person typed in the list's search field, as typed.
    pub(crate) search: String,
    /// The filters the person chose.
    pub(crate) filters: Vec<Filter>,
    /// Whether the row of filters stands open, even with none chosen.
    pub(crate) filters_open: bool,
}

impl ListChoices {
    /// What a read of the list asks: the sort, the search when it is more than white space,
    /// and the filters.
    pub fn query(&self) -> ListQuery {
        let search = self.search.trim();
        ListQuery {
            sort: self.sort.clone(),
            search: (!search.is_empty()).then(|| search.to_string()),
            filters: self.filters.clone(),
        }
    }

    /// Whether a search or a filter is on.
    pub fn is_finding(&self) -> bool {
        !self.filters.is_empty() || !self.search.trim().is_empty()
    }
}

/// What a person chose in each list, by the list's id. Shared by the window and its list view.
pub type FindBook = Rc<RefCell<HashMap<String, ListChoices>>>;

/// How many rows match the open list read, as the window shows it: of the list's whole
/// count when that is known, or on its own otherwise.
pub type MatchingCell = Rc<Cell<Option<u64>>>;

/// A count written the way people write it: 1,284.
fn grouped(number: u64) -> String {
    let digits = number.to_string();
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    grouped
}

/// The words that say how many rows match: `12 of 340` when the list's count is known,
/// else `12 matches` or `1 match`.
pub fn matching_words(matching: u64, total: Option<u64>) -> String {
    match total {
        Some(total) => format!("{} of {}", grouped(matching), grouped(total)),
        None if matching == 1 => "1 match".to_string(),
        None => format!("{} matches", grouped(matching)),
    }
}

#[cfg(test)]
mod tests {
    use super::matching_words;

    #[test]
    fn how_many_rows_match_is_said_in_three_ways() {
        assert_eq!(matching_words(12, Some(340)), "12 of 340");
        assert_eq!(matching_words(12, None), "12 matches");
        assert_eq!(matching_words(1, None), "1 match");
        assert_eq!(matching_words(1_204, Some(12_040)), "1,204 of 12,040");
    }
}
