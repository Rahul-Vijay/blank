//! What tells the person what happened and what needs them, outside the view itself.

use blank_core::TodayItem;

/// The ids of the rows on Today that ask a person to decide, in order.
pub fn asking_ids(today: &[TodayItem]) -> Vec<i64> {
    let mut ids: Vec<i64> = today
        .iter()
        .filter(|item| item.asks())
        .map(|item| item.id)
        .collect();
    ids.sort_unstable();
    ids
}

/// The rows a turn prepared: the rows that ask now and did not ask before the request was
/// sent, in order.
pub fn prepared_ids(before: &[i64], today: &[TodayItem]) -> Vec<i64> {
    asking_ids(today)
        .into_iter()
        .filter(|id| !before.contains(id))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use blank_core::{ItemState, TodayItem};

    /// A Today row in a state.
    fn row(id: i64, state: ItemState) -> TodayItem {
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
        }
    }

    /// A turn prepares the rows that ask now and did not ask before it was sent.
    #[test]
    fn prepared_rows_are_the_ones_that_started_to_ask() {
        let before_rows = [row(1, ItemState::Waiting), row(2, ItemState::Held)];
        let before = asking_ids(&before_rows);
        assert_eq!(before, vec![1]);

        let after = [
            row(1, ItemState::Approved),
            row(2, ItemState::Waiting),
            row(4, ItemState::NeedsLook),
            row(5, ItemState::Held),
            row(3, ItemState::Waiting),
        ];
        assert_eq!(prepared_ids(&before, &after), vec![2, 3, 4]);
        assert_eq!(prepared_ids(&before, &before_rows), Vec::<i64>::new());
    }
}
