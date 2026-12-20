//! Small pieces of logic for changing a value on a sheet by hand.

use blank_core::Json;

/// Whether two stored values are the same value. Numbers compare by what they hold,
/// so `6500` and `6500.0` are the same.
pub fn value_equal(a: &Json, b: &Json) -> bool {
    match (a, b) {
        (Json::Number(left), Json::Number(right)) => match (left.as_f64(), right.as_f64()) {
            (Some(left), Some(right)) => left == right,
            _ => left == right,
        },
        _ => a == b,
    }
}

/// The text a stored value holds for a text field.
pub fn stored_text(value: &Json) -> String {
    match value {
        Json::String(text) => text.clone(),
        Json::Null => String::new(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use blank_core::parse_json;

    fn json(text: &str) -> Json {
        parse_json(text).expect("the test's own JSON reads")
    }

    #[test]
    fn tells_whether_a_stored_value_changed() {
        assert!(value_equal(&Json::Null, &Json::Null));
        assert!(value_equal(&json("6500"), &json("6500.0")));
        assert!(value_equal(&json("\"To do\""), &json("\"To do\"")));
        assert!(!value_equal(&Json::Null, &json("\"\"")));
        assert!(!value_equal(&json("6500"), &json("6501")));
        assert!(!value_equal(&json("1"), &json("\"1\"")));
    }
}
