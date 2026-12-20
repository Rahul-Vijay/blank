//! Small pieces of logic for changing a value on a sheet by hand.

use blank_core::{FieldKind, Json};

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

/// What stands before the first digit of a shown money value, such as `£` or `-$`.
pub fn money_sign(shown: &str) -> Option<String> {
    let index = shown.find(|ch: char| ch.is_ascii_digit())?;
    let sign = &shown[..index];
    (!sign.trim().is_empty()).then(|| sign.to_string())
}

/// A new number as a list shows it, keeping a money sign or percent mark the field had.
pub fn shown_number(kind: FieldKind, number: &str, old_shown: &str) -> String {
    match kind {
        FieldKind::Money => match money_sign(old_shown) {
            Some(sign) => format!("{sign}{number}"),
            None => number.to_string(),
        },
        FieldKind::Percent if old_shown.ends_with('%') => format!("{number}%"),
        _ => number.to_string(),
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
