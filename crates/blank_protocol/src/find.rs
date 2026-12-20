//! What the calls for an action and for a column's values are asked with and answer.

use blank_core::Origin;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Asks to run an action a sheet or a page offers. It has no `Debug`, so that what a
/// person typed into the action's fields is never printed by accident.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Act {
    /// The sheet or page that offers the action.
    pub from: Origin,
    /// The action's name without `act_`.
    pub act: String,
    /// The answers to what the action asks for first, by name.
    #[serde(default)]
    pub input: Value,
}
