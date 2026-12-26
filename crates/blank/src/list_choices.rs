//! What a person has chosen in each list: its sort, its search text and its filters.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
};

use blank_core::{ColumnKind, Filter, ListQuery, SavedView, SortBy};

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
    /// The name of the saved view chosen, when one is.
    pub(crate) view: Option<String>,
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
pub(crate) fn grouped(number: u64) -> String {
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

/// Whether what the person chose in the list differs from the view's own filters and sort.
pub fn view_changed(view: &SavedView, choices: &ListChoices) -> bool {
    choices.filters != view.filters || choices.sort != view.sort
}

/// A day written as the app writes days, such as `Dec 1`, from `YYYY-MM-DD`.
fn written_day(day: &str) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let mut parts = day.split('-');
    let (Some(year), Some(month), Some(day)) = (parts.next(), parts.next(), parts.next()) else {
        return day.to_string();
    };
    let Ok(month) = month.parse::<usize>() else {
        return day.to_string();
    };
    let Ok(day_number) = day.parse::<u32>() else {
        return day.to_string();
    };
    let Some(name) = MONTHS.get(month.wrapping_sub(1)) else {
        return format!("{year}-{month:02}-{day_number:02}");
    };
    format!("{name} {day_number}")
}

/// The words of one filter's chip: its column and the values kept, or the range it keeps.
pub fn filter_words(filter: &Filter, kind: ColumnKind) -> String {
    let column = &filter.column;
    if !filter.keep.is_empty() {
        let shown: Vec<String> = filter
            .keep
            .iter()
            .map(|value| {
                if value.is_empty() {
                    "Empty".to_string()
                } else if kind == ColumnKind::Flag && value == "true" {
                    "Yes".to_string()
                } else if kind == ColumnKind::Flag && value == "false" {
                    "No".to_string()
                } else {
                    value.clone()
                }
            })
            .collect();
        let values = if shown.len() > 3 {
            format!("{} and {} more", shown[..2].join(", "), shown.len() - 2)
        } else {
            shown.join(", ")
        };
        return format!("{column}: {values}");
    }
    let end = |value: &str| match kind {
        ColumnKind::Date => written_day(value),
        _ => value.to_string(),
    };
    match (&filter.from, &filter.to) {
        (Some(from), Some(to)) => format!("{column}: {} to {}", end(from), end(to)),
        (Some(from), None) => format!("{column}: from {}", end(from)),
        (None, Some(to)) => format!("{column}: to {}", end(to)),
        (None, None) => column.clone(),
    }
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
    use super::{ListChoices, filter_words, matching_words, view_changed};
    use blank_core::{ColumnKind, Filter, SavedView, SortBy};

    #[test]
    fn how_many_rows_match_is_said_in_three_ways() {
        assert_eq!(matching_words(12, Some(340)), "12 of 340");
        assert_eq!(matching_words(12, None), "12 matches");
        assert_eq!(matching_words(1, None), "1 match");
        assert_eq!(matching_words(1_204, Some(12_040)), "1,204 of 12,040");
    }

    #[test]
    fn a_filter_chip_says_what_it_keeps() {
        let keep = |column: &str, values: &[&str]| Filter {
            column: column.to_string(),
            keep: values.iter().map(|value| value.to_string()).collect(),
            from: None,
            to: None,
        };
        assert_eq!(
            filter_words(&keep("Priority", &["High", "Medium"]), ColumnKind::Text),
            "Priority: High, Medium"
        );
        assert_eq!(
            filter_words(
                &keep("Priority", &["High", "Medium", "Low", "Urgent"]),
                ColumnKind::Text
            ),
            "Priority: High, Medium and 2 more"
        );
        assert_eq!(
            filter_words(&keep("Rush", &["true", "false"]), ColumnKind::Flag),
            "Rush: Yes, No"
        );
        assert_eq!(
            filter_words(&keep("Notes", &[""]), ColumnKind::Text),
            "Notes: Empty"
        );
        let range = Filter {
            column: "Due".to_string(),
            keep: Vec::new(),
            from: Some("2026-12-01".to_string()),
            to: Some("2026-12-24".to_string()),
        };
        assert_eq!(
            filter_words(&range, ColumnKind::Date),
            "Due: Dec 1 to Dec 24"
        );
        let from_only = Filter {
            from: Some("2026-12-01".to_string()),
            to: None,
            ..range.clone()
        };
        assert_eq!(
            filter_words(&from_only, ColumnKind::Date),
            "Due: from Dec 1"
        );
        let to_only = Filter {
            from: None,
            to: Some("2026-12-24".to_string()),
            ..range
        };
        assert_eq!(filter_words(&to_only, ColumnKind::Date), "Due: to Dec 24");
        let amount = Filter {
            column: "Amount".to_string(),
            keep: Vec::new(),
            from: Some("100".to_string()),
            to: Some("500".to_string()),
        };
        assert_eq!(
            filter_words(&amount, ColumnKind::Number),
            "Amount: 100 to 500"
        );
    }

    #[test]
    fn a_chosen_view_is_changed_only_when_the_filters_or_sort_differ() {
        let filter = Filter {
            column: "Priority".to_string(),
            keep: vec!["High".to_string()],
            from: None,
            to: None,
        };
        let view = SavedView {
            name: "High first".to_string(),
            filters: vec![filter.clone()],
            sort: Some(SortBy {
                column: "Due".to_string(),
                descending: false,
            }),
        };
        let mut choices = ListChoices {
            sort: view.sort.clone(),
            filters: view.filters.clone(),
            ..ListChoices::default()
        };
        assert!(!view_changed(&view, &choices));
        choices.sort = Some(SortBy {
            column: "Due".to_string(),
            descending: true,
        });
        assert!(view_changed(&view, &choices));
        choices.sort = view.sort.clone();
        choices.filters.clear();
        assert!(view_changed(&view, &choices));
        choices.filters = vec![filter];
        assert!(!view_changed(&view, &choices));
    }
}
