//! The changes a list's calendar makes to its rows.

use blank_core::{CalendarItemRow, CalendarPage, DayMove, Json, JsonMap};

use crate::days::{add_days, day_text, days_from_civil, parse_day, weekday};

/// Whether items of `calendar` may be moved, when the list's calendar declares an end.
pub(super) fn can_move(calendar: &CalendarPage, end_declared: bool) -> bool {
    let Some(move_day) = calendar.move_day.as_ref() else {
        return false;
    };
    !end_declared || move_day.end.is_some()
}

/// Whether items of `calendar` may have their end stretched.
pub(super) fn can_stretch(calendar: &CalendarPage) -> bool {
    calendar
        .move_day
        .as_ref()
        .and_then(|move_day| move_day.end.as_ref())
        .is_some_and(|end| end.time)
}

/// The Monday and Sunday of the week that `day` falls in, as `YYYY-MM-DD`.
pub(super) fn week_span(day: &str) -> Option<(String, String)> {
    let day = parse_day(day)?;
    let monday = add_days(day, -(weekday(day) as i64));
    Some((day_text(monday), day_text(add_days(monday, 6))))
}

/// The day `delta` days from `day`, written `YYYY-MM-DD`.
pub(super) fn shift_day(day: &str, delta: i64) -> Option<String> {
    Some(day_text(add_days(parse_day(day)?, delta)))
}

/// Each day from `first` through `last`, both included, written `YYYY-MM-DD`.
pub(super) fn span_days(first: &str, last: &str) -> Vec<String> {
    let (Some(first), Some(last)) = (parse_day(first), parse_day(last)) else {
        return Vec::new();
    };
    let count = days_from_civil(last) - days_from_civil(first);
    if count < 0 {
        return Vec::new();
    }
    (0..=count)
        .map(|offset| day_text(add_days(first, offset)))
        .collect()
}

/// The time a minute after midnight is written, such as `9:12 am` or `12:00 pm`.
pub(super) fn time_text(minute: u16) -> String {
    let hour = minute / 60;
    let suffix = if hour < 12 { "am" } else { "pm" };
    let shown = match hour % 12 {
        0 => 12,
        other => other,
    };
    format!("{shown}:{:02} {suffix}", minute % 60)
}

/// The value a day column holds when the item lands on `day`, at `minute` when a timed
/// block was dragged there and at its own time of day otherwise.
fn day_value(move_day: &DayMove, item: &CalendarItemRow, day: &str, minute: Option<u16>) -> String {
    match minute {
        Some(minute) if move_day.time => format!("{day} {}", time_text(minute)),
        Some(_) => day.to_string(),
        None => match item.time.as_deref().filter(|time| !time.is_empty()) {
            Some(time) if move_day.time => format!("{day} {time}"),
            _ => day.to_string(),
        },
    }
}

/// The value an end column holds when the item moves from `item.day` to `day`, by the same
/// days and, when `minute` is given, the same minutes.
fn end_value(
    end_time: bool,
    item: &CalendarItemRow,
    day_delta: i64,
    minute: Option<u16>,
) -> Option<String> {
    let end_day = item.end_day.as_deref().and_then(parse_day)?;
    if let Some(minute) = minute
        && end_time
    {
        let old_start = item.minute.unwrap_or(0);
        let delta = i32::from(minute) - i32::from(old_start);
        let old_end = i32::from(
            item.end_minute
                .unwrap_or_else(|| old_start.saturating_add(60)),
        );
        let total = old_end + delta;
        let shifted = add_days(end_day, day_delta + i64::from(total.div_euclid(1440)));
        let end_minute = u16::try_from(total.rem_euclid(1440)).unwrap_or(0);
        return Some(format!("{} {}", day_text(shifted), time_text(end_minute)));
    }
    let shifted = day_text(add_days(end_day, day_delta));
    if end_time && let Some(time) = item.end_time.as_deref().filter(|time| !time.is_empty()) {
        return Some(format!("{shifted} {time}"));
    }
    Some(shifted)
}

/// The hand change that moves the end of `item` to `end_day` at `end_minute`.
pub(super) fn stretch_change(
    move_day: &DayMove,
    item: &CalendarItemRow,
    end_day: &str,
    end_minute: u16,
) -> Option<Json> {
    let end_column = move_day.end.as_ref()?;
    let end_day = parse_day(end_day)?;
    let value = if end_column.time {
        format!("{} {}", day_text(end_day), time_text(end_minute))
    } else {
        day_text(end_day)
    };
    let mut set = JsonMap::new();
    set.insert(end_column.column.clone(), Json::String(value));
    let mut change = JsonMap::new();
    change.insert("op".to_string(), Json::String("update".to_string()));
    change.insert("table".to_string(), Json::String(move_day.table.clone()));
    change.insert(
        "key".to_string(),
        item.row_key.clone().unwrap_or(Json::Null),
    );
    change.insert("set".to_string(), Json::Object(set));
    Some(Json::Object(change))
}

/// The hand change that moves `item` to `day`, and to `minute` when a timed block was
/// dragged there. `None` when the item's day is not a real day.
pub(super) fn move_change(
    move_day: &DayMove,
    item: &CalendarItemRow,
    day: &str,
    minute: Option<u16>,
) -> Option<Json> {
    let old_day = parse_day(&item.day)?;
    let new_day = parse_day(day)?;
    let day_delta = days_from_civil(new_day) - days_from_civil(old_day);
    let mut set = JsonMap::new();
    set.insert(
        move_day.column.clone(),
        Json::String(day_value(move_day, item, day, minute)),
    );
    if let Some(end_column) = move_day.end.as_ref()
        && let Some(value) = end_value(end_column.time, item, day_delta, minute)
    {
        set.insert(end_column.column.clone(), Json::String(value));
    }
    let mut change = JsonMap::new();
    change.insert("op".to_string(), Json::String("update".to_string()));
    change.insert("table".to_string(), Json::String(move_day.table.clone()));
    change.insert(
        "key".to_string(),
        item.row_key.clone().unwrap_or(Json::Null),
    );
    change.insert("set".to_string(), Json::Object(set));
    Some(Json::Object(change))
}

#[cfg(test)]
mod tests {
    use super::*;
    use blank_core::SpanColumn;

    fn item() -> CalendarItemRow {
        CalendarItemRow {
            day: "2026-12-21".to_string(),
            time: Some("11:30 pm".to_string()),
            minute: Some(1410),
            end_day: Some("2026-12-22".to_string()),
            end_time: Some("12:30 am".to_string()),
            end_minute: Some(30),
            name: "Job".to_string(),
            detail: String::new(),
            row_key: Some(Json::String("7".to_string())),
            opens: None,
        }
    }

    fn move_day() -> DayMove {
        DayMove {
            table: "jobs".to_string(),
            column: "starts_at".to_string(),
            time: true,
            end: Some(SpanColumn {
                column: "ends_at".to_string(),
                time: true,
            }),
        }
    }

    #[test]
    fn a_calendar_move_keeps_each_time_and_moves_the_end_with_the_start() {
        let moved = move_change(&move_day(), &item(), "2026-12-22", Some(30)).expect("a change");
        assert_eq!(
            moved["set"]["starts_at"],
            Json::String("2026-12-22 12:30 am".to_string())
        );
        assert_eq!(
            moved["set"]["ends_at"],
            Json::String("2026-12-22 1:30 am".to_string())
        );
        let whole_days = move_change(&move_day(), &item(), "2026-12-23", None).expect("a change");
        assert_eq!(
            whole_days["set"]["starts_at"],
            Json::String("2026-12-23 11:30 pm".to_string())
        );
        assert_eq!(
            whole_days["set"]["ends_at"],
            Json::String("2026-12-24 12:30 am".to_string())
        );
        let stretched = stretch_change(&move_day(), &item(), "2026-12-21", 630).expect("a change");
        assert_eq!(
            stretched["set"]["ends_at"],
            Json::String("2026-12-21 10:30 am".to_string())
        );
        assert_eq!(stretched["set"].as_object().unwrap().len(), 1);
    }

    #[test]
    fn moving_needs_the_end_when_the_calendar_declares_one() {
        let mut calendar = CalendarPage::default();
        let mut move_day = move_day();
        assert!(!can_move(&calendar, false));
        calendar.move_day = Some(move_day.clone());
        assert!(can_move(&calendar, false));
        move_day.end = None;
        calendar.move_day = Some(move_day);
        assert!(!can_move(&calendar, true));
        assert!(can_move(&calendar, false));
    }
}
