//! What a person has chosen in each list: its sort, its search text and its filters.

use std::{cell::RefCell, collections::HashMap, rc::Rc};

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
}

/// What a person chose in each list, by the list's id. Shared by the window and its list view.
pub type FindBook = Rc<RefCell<HashMap<String, ListChoices>>>;
