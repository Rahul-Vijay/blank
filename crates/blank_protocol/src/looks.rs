//! What the call for arranging a list's columns is asked with and answers.

use blank_core::ListLook;
use serde::{Deserialize, Serialize};

/// Asks to keep how a person arranged one list's columns for themselves.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Arrange {
    /// The list's id.
    pub list: String,
    /// The whole look to put in place. An empty look removes the arrangement.
    pub look: ListLook,
}

/// How arranging a list's columns went.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Arranged {
    /// True when the look was kept.
    pub done: bool,
    /// One plain sentence for the person when it was refused.
    #[serde(default)]
    pub refusal: Option<String>,
}
