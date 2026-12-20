//! Rows a person ticked in a list: kept by their keys, and the changes one call makes for them.

use blank_core::Json;

/// Whether `keys` holds `key`.
pub(crate) fn holds(keys: &[Json], key: &Json) -> bool {
    keys.iter().any(|held| held == key)
}

/// Adds or removes `key` from `keys`, keeping the order the rows were ticked in.
pub(crate) fn set_held(keys: &mut Vec<Json>, key: Json, held: bool) {
    if held {
        if !holds(keys, &key) {
            keys.push(key);
        }
    } else {
        keys.retain(|held_key| held_key != &key);
    }
}

/// Keeps only the keys that are still among `row_keys`, in the order they were ticked.
pub(crate) fn prune(keys: &mut Vec<Json>, row_keys: &[Json]) {
    keys.retain(|key| row_keys.contains(key));
}
