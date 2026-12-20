//! The pages a workspace has: screens of blocks named in the top bar.

use serde::{Deserialize, Serialize};

/// One page as the top bar shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageSummary {
    /// The id of the page: the part after `page_` in its function's name.
    pub id: String,
    /// The name people see.
    pub name: String,
}
