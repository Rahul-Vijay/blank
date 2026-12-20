//! Small pieces of logic for changing a value on a sheet by hand.

use std::time::{SystemTime, UNIX_EPOCH};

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

/// A link key as the pick-list names it, so the key and its row can be found again.
pub fn key_text(key: &Json) -> String {
    match key {
        Json::String(text) => text.clone(),
        other => other.to_string(),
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

/// The stored value a cleared text is sent as: `null` where the stored value was already
/// `null`, and an empty text otherwise, which a column that takes no null also takes.
pub fn cleared_text(stored: &Json) -> Json {
    match stored {
        Json::Null => Json::Null,
        _ => Json::String(String::new()),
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

/// The wall day and time of a stored moment, as the row gave them.
pub struct MomentParts {
    pub day: Option<String>,
    pub time: String,
}

/// Reads a moment as the `row` call gives it, such as `2026-12-24T09:30:00+05:30`.
pub fn read_moment(value: &Json) -> MomentParts {
    let default = MomentParts {
        day: None,
        time: String::new(),
    };
    let Json::String(text) = value else {
        return default;
    };
    let bytes = text.as_bytes();
    let day = if bytes.len() >= 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes[..4].iter().all(u8::is_ascii_digit)
        && bytes[5..7].iter().all(u8::is_ascii_digit)
        && bytes[8..10].iter().all(u8::is_ascii_digit)
    {
        Some(text[..10].to_string())
    } else {
        None
    };
    let time = if bytes.len() >= 16
        && matches!(bytes[10], b'T' | b' ')
        && bytes[13] == b':'
        && let Some(time) = normalize_time(&text[11..16])
    {
        time
    } else {
        String::new()
    };
    MomentParts { day, time }
}

/// Reads a time a person typed, such as `14:30`, and writes it as `HH:MM`.
pub fn normalize_time(text: &str) -> Option<String> {
    let text = text.trim();
    let (hours, minutes) = text.split_once(':')?;
    if hours.is_empty()
        || minutes.is_empty()
        || hours.len() > 2
        || minutes.len() != 2
        || !hours.bytes().all(|byte| byte.is_ascii_digit())
        || !minutes.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    let hours: u32 = hours.parse().ok()?;
    let minutes: u32 = minutes.parse().ok()?;
    if hours > 23 || minutes > 59 {
        return None;
    }
    Some(format!("{hours:02}:{minutes:02}"))
}

/// The address a person opens from a field of `kind`, or `None` when there is nothing
/// safe to open. The value itself is never logged.
pub fn open_address(kind: FieldKind, value: &str) -> Option<String> {
    let value = value.trim();
    if value.is_empty() || value.chars().any(char::is_control) {
        return None;
    }
    match kind {
        FieldKind::Email => Some(format!("mailto:{value}")),
        FieldKind::Phone => Some(format!("tel:{value}")),
        FieldKind::Web => {
            if value.starts_with("https://") || value.starts_with("http://") {
                Some(value.to_string())
            } else {
                Some(format!("https://{value}"))
            }
        }
        _ => None,
    }
}

/// Today's day in UTC, as `YYYY-MM-DD`. The workspace's day is not given in this shape.
pub fn today_utc() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0);
    let days = seconds.div_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = year + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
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

    #[test]
    fn clearing_text_never_sends_null_to_a_column_that_held_text() {
        assert_eq!(cleared_text(&json("\"old\"")), Json::String(String::new()));
        assert_eq!(cleared_text(&json("\"\"")), Json::String(String::new()));
        assert_eq!(cleared_text(&Json::Null), Json::Null);
    }

    #[test]
    fn opens_only_an_address_of_the_right_kind() {
        assert_eq!(
            open_address(FieldKind::Email, "hana@marlowbakery.example"),
            Some("mailto:hana@marlowbakery.example".to_string())
        );
        assert_eq!(
            open_address(FieldKind::Phone, "(512) 555-0142"),
            Some("tel:(512) 555-0142".to_string())
        );
        assert_eq!(
            open_address(FieldKind::Web, "https://example.com/menu"),
            Some("https://example.com/menu".to_string())
        );
        assert_eq!(
            open_address(FieldKind::Web, "http://example.com"),
            Some("http://example.com".to_string())
        );
        assert_eq!(
            open_address(FieldKind::Web, "example.com"),
            Some("https://example.com".to_string())
        );
        assert_eq!(open_address(FieldKind::Email, ""), None);
        assert_eq!(open_address(FieldKind::Web, "   "), None);
        assert_eq!(open_address(FieldKind::Text, "https://example.com"), None);
        assert_eq!(
            open_address(FieldKind::Web, "https://example.com/\nelsewhere"),
            None
        );
    }
}
