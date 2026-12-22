//! What the server and the app say to ask for a picture of a screen and answer it.

use serde::{Deserialize, Serialize};

/// Which screen a picture shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "screen", rename_all = "snake_case")]
pub enum LookAt {
    /// What Today shows.
    Today,
    /// One list, by its id. `form` opens its new-row form under the rows.
    List {
        list: String,
        #[serde(default, skip_serializing_if = "is_false")]
        form: bool,
    },
    /// One sheet, by its kind and key.
    Sheet { kind: String, key: String },
    /// One page, by its id.
    Page { page: String },
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// The size of a picture in points.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LookSize {
    pub width: u32,
    pub height: u32,
}
