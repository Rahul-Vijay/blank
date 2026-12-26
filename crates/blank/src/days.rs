//! Days of the Gregorian calendar, with their arithmetic and names.

/// The weekdays in words, Monday first.
pub(crate) const WEEKDAY_NAMES: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

/// The weekdays as short names, Monday first.
pub(crate) const WEEKDAY_SHORT: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/// The months in words, January first.
pub(crate) const MONTH_NAMES: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// A day of the calendar's own arithmetic: a real date in the Gregorian calendar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Day {
    /// The year, such as 2026.
    pub(crate) year: i32,
    /// The month, from 1 for January to 12 for December.
    pub(crate) month: u8,
    /// The day of the month, from 1.
    pub(crate) day: u8,
}

/// Reads a month written `YYYY-MM`.
pub(crate) fn parse_month(value: &str) -> Option<(i32, u8)> {
    let bytes = value.as_bytes();
    if bytes.len() != 7 || bytes[4] != b'-' {
        return None;
    }
    if bytes
        .iter()
        .enumerate()
        .any(|(at, byte)| at != 4 && !byte.is_ascii_digit())
    {
        return None;
    }
    let year = value[0..4].parse::<i32>().ok()?;
    let month = value[5..7].parse::<u8>().ok()?;
    if year < 1 || !(1..=12).contains(&month) {
        return None;
    }
    Some((year, month))
}

/// Reads a day written `YYYY-MM-DD`. `None` unless it is a real day.
pub(crate) fn parse_day(value: &str) -> Option<Day> {
    let bytes = value.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    if bytes
        .iter()
        .enumerate()
        .any(|(at, byte)| at != 4 && at != 7 && !byte.is_ascii_digit())
    {
        return None;
    }
    let year = value[0..4].parse::<i32>().ok()?;
    let month = value[5..7].parse::<u8>().ok()?;
    let day = value[8..10].parse::<u8>().ok()?;
    if year < 1 || !(1..=12).contains(&month) || day < 1 || day > month_len(year, month) {
        return None;
    }
    Some(Day { year, month, day })
}

/// Whether `year` has a leap day.
pub(crate) fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// How many days the month has.
pub(crate) fn month_len(year: i32, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if is_leap_year(year) => 29,
        _ => 28,
    }
}

/// The days from 1 January 1970 to `day`, which may be before it.
pub(crate) fn days_from_civil(day: Day) -> i64 {
    let month = i64::from(day.month);
    let year = if month <= 2 {
        i64::from(day.year) - 1
    } else {
        i64::from(day.year)
    };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let day_of_year =
        (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(day.day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The day that is `days` days from 1 January 1970.
pub(crate) fn day_from_days(days: i64) -> Day {
    let shifted = days + 719_468;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let day_of_era = shifted - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_part = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_part + 2) / 5 + 1;
    let month = month_part + if month_part < 10 { 3 } else { -9 };
    Day {
        year: (year + if month <= 2 { 1 } else { 0 }) as i32,
        month: month as u8,
        day: day as u8,
    }
}

/// The day `delta` days away.
pub(crate) fn add_days(day: Day, delta: i64) -> Day {
    day_from_days(days_from_civil(day) + delta)
}

/// The day `delta` months away, keeping its number or taking the month's last day when the
/// month has fewer.
pub(crate) fn shift_month(day: Day, delta: i32) -> Day {
    shift_month_to(day, delta, day.day)
}

/// The day `delta` months away with `day_number` when the month has it, else the month's
/// last day.
pub(crate) fn shift_month_to(day: Day, delta: i32, day_number: u8) -> Day {
    let total = i64::from(day.year) * 12 + i64::from(day.month) - 1 + i64::from(delta);
    let year = total.div_euclid(12) as i32;
    let month = (total.rem_euclid(12) + 1) as u8;
    Day {
        year,
        month,
        day: day_number.min(month_len(year, month)),
    }
}

/// The weekday of `day`, from 0 for Monday to 6 for Sunday.
pub(crate) fn weekday(day: Day) -> usize {
    (days_from_civil(day) + 3).rem_euclid(7) as usize
}

/// The weekday the month starts on, from 0 for Monday to 6 for Sunday.
pub(crate) fn first_weekday(year: i32, month: u8) -> usize {
    weekday(Day {
        year,
        month,
        day: 1,
    })
}

/// How many weeks the month takes, each starting on a Monday.
pub(crate) fn weeks_in_month(year: i32, month: u8) -> usize {
    let len = usize::from(month_len(year, month));
    (first_weekday(year, month) + len).div_ceil(7)
}

/// The day written `YYYY-MM-DD`.
pub(crate) fn day_text(day: Day) -> String {
    format!("{:04}-{:02}-{:02}", day.year, day.month, day.day)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> Day {
        parse_day(text).expect("a real day")
    }

    #[test]
    fn months_start_on_their_weekday_and_take_four_to_six_weeks() {
        assert_eq!(first_weekday(2026, 12), 1);
        assert_eq!(weeks_in_month(2026, 12), 5);
        assert_eq!(first_weekday(2026, 11), 6);
        assert_eq!(weeks_in_month(2026, 11), 6);
        assert_eq!(first_weekday(2027, 2), 0);
        assert_eq!(weeks_in_month(2027, 2), 4);
        assert_eq!(first_weekday(2028, 2), 1);
        assert_eq!(month_len(2028, 2), 29);
        assert_eq!(weeks_in_month(2028, 2), 5);
        assert_eq!(weekday(day("2026-12-20")), 6);
    }
}
