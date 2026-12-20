//! A calendar block drawn as a month, with each day's items and an opened day beneath it.

use blank_core::{Block, CalendarItem};
use blank_theme::ActiveTheme;
use blank_ui::TextStyles;
use gpui::{
    App, Context, FocusHandle, Focusable, IntoElement, Render, ScrollHandle, Window, div,
    prelude::*, px,
};

/// The weekdays as short names, Monday first.
const WEEKDAY_SHORT: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/// The months in words, January first.
const MONTH_NAMES: [&str; 12] = [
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

/// The least height of one week's row of cells.
const MIN_WEEK_HEIGHT: f32 = 96.0;

/// A day of the calendar's own arithmetic: a real date in the Gregorian calendar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Day {
    year: i32,
    month: u8,
    day: u8,
}

/// Reads a day written `YYYY-MM-DD`. `None` unless it is a real day.
fn parse_day(value: &str) -> Option<Day> {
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
fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// How many days the month has.
fn month_len(year: i32, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if is_leap_year(year) => 29,
        _ => 28,
    }
}

/// The days from 1 January 1970 to `day`, which may be before it.
fn days_from_civil(day: Day) -> i64 {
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

/// The weekday of `day`, from 0 for Monday to 6 for Sunday.
fn weekday(day: Day) -> usize {
    (days_from_civil(day) + 3).rem_euclid(7) as usize
}

/// The weekday the month starts on, from 0 for Monday to 6 for Sunday.
fn first_weekday(year: i32, month: u8) -> usize {
    weekday(Day {
        year,
        month,
        day: 1,
    })
}

/// How many weeks the month takes, each starting on a Monday.
fn weeks_in_month(year: i32, month: u8) -> usize {
    let len = usize::from(month_len(year, month));
    (first_weekday(year, month) + len).div_ceil(7)
}

/// One item of the block, with its day already read. Items whose day cannot be read are
/// left out.
struct Entry {
    day: Day,
    item: CalendarItem,
}

/// The items of a calendar block whose day can be read, in the order the block gives them.
fn entries_from(items: &[CalendarItem]) -> Vec<Entry> {
    items
        .iter()
        .filter_map(|item| {
            let day = parse_day(&item.day)?;
            Some(Entry {
                day,
                item: item.clone(),
            })
        })
        .collect()
}

/// A calendar block drawn as one month, with its days and items.
pub struct CalendarView {
    title: String,
    entries: Vec<Entry>,
    today: Option<Day>,
    selected: Day,
    focus_handle: FocusHandle,
    scroll: ScrollHandle,
}

impl CalendarView {
    /// Makes a view of `block` showing today's month, with the keys on today. `today` is
    /// written `YYYY-MM-DD`.
    pub fn new(block: &Block, today: &str, cx: &mut Context<Self>) -> Self {
        let (title, entries) = match block {
            Block::Calendar { title, items } => (title.clone(), entries_from(items)),
            _ => (String::new(), Vec::new()),
        };
        let today = parse_day(today);
        let selected = today
            .or_else(|| entries.first().map(|entry| entry.day))
            .unwrap_or(Day {
                year: 1970,
                month: 1,
                day: 1,
            });
        Self {
            title,
            entries,
            today,
            selected,
            focus_handle: cx.focus_handle().tab_stop(true),
            scroll: ScrollHandle::new(),
        }
    }

    /// Gives the view a new block. It stays on the month it shows, keeps the keys where
    /// they are, and keeps the opened day open.
    pub fn set_block(&mut self, block: &Block, cx: &mut Context<Self>) {
        if let Block::Calendar { title, items } = block {
            self.title = title.clone();
            self.entries = entries_from(items);
            cx.notify();
        }
    }
}

impl Focusable for CalendarView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for CalendarView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;
        let year = self.selected.year;
        let month = self.selected.month;
        let len = month_len(year, month);
        let first = first_weekday(year, month);
        let weeks = weeks_in_month(year, month);
        let min_grid_height = weeks as f32 * MIN_WEEK_HEIGHT + 2.0;

        let title = div()
            .flex_none()
            .truncate()
            .text_strong()
            .text_color(colors.ink)
            .child(self.title.clone());

        let month_line = div()
            .flex_none()
            .mt(px(8.0))
            .h(px(32.0))
            .flex()
            .items_center()
            .child(div().text_strong().text_color(colors.ink).child(format!(
                "{} {}",
                MONTH_NAMES[usize::from(month - 1)],
                year
            )));

        let weekday_line = div()
            .flex_none()
            .h(px(24.0))
            .flex()
            .items_center()
            .children(WEEKDAY_SHORT.into_iter().map(|name| {
                div()
                    .flex_1()
                    .min_w_0()
                    .pl(px(6.0))
                    .text_meta()
                    .text_color(colors.ink_3)
                    .child(name)
            }));

        let mut grid = div()
            .id("calendar-grid")
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(min_grid_height))
            .border_1()
            .border_color(colors.hairline);

        for week in 0..weeks {
            let mut row = div()
                .flex()
                .flex_1()
                .min_h(px(MIN_WEEK_HEIGHT))
                .when(week + 1 < weeks, |this| {
                    this.border_b_1().border_color(colors.hairline)
                });
            for column in 0..7 {
                let index = week * 7 + column;
                let day_number = index as isize - first as isize + 1;
                let mut cell = div().flex_1().min_w_0().when(column < 6, |this| {
                    this.border_r_1().border_color(colors.hairline)
                });
                if day_number >= 1 && day_number <= isize::from(len) {
                    let day = Day {
                        year,
                        month,
                        day: day_number as u8,
                    };
                    let is_today = self.today == Some(day);
                    let is_selected = self.selected == day;
                    let number_color = if is_today { colors.ink } else { colors.ink_2 };
                    cell = cell
                        .p(px(6.0))
                        .flex()
                        .flex_col()
                        .when(is_selected, |this| this.bg(colors.raised))
                        .child(
                            div()
                                .flex_none()
                                .self_start()
                                .flex()
                                .items_center()
                                .justify_center()
                                .h(px(20.0))
                                .min_w(px(20.0))
                                .text_meta()
                                .text_color(number_color)
                                .when(is_today, |this| {
                                    this.border_1()
                                        .border_color(colors.hairline_strong)
                                        .rounded(px(6.0))
                                })
                                .child(day.day.to_string()),
                        );
                    let day_entries: Vec<&Entry> = self
                        .entries
                        .iter()
                        .filter(|entry| entry.day == day)
                        .collect();
                    if !day_entries.is_empty() {
                        let mut list = div()
                            .mt(px(4.0))
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .min_w_0()
                            .min_h_0()
                            .flex_shrink(1.0);
                        for (slot, entry) in day_entries.iter().take(3).enumerate() {
                            list = list.child(
                                div()
                                    .id(("calendar-item", index * 3 + slot))
                                    .flex_shrink(1.0)
                                    .min_h_0()
                                    .h(px(20.0))
                                    .min_w_0()
                                    .flex()
                                    .items_center()
                                    .text_meta()
                                    .text_color(colors.ink)
                                    .child(
                                        div().min_w_0().truncate().child(entry.item.name.clone()),
                                    ),
                            );
                        }
                        if day_entries.len() > 3 {
                            list = list.child(
                                div()
                                    .flex_shrink(1.0)
                                    .min_h_0()
                                    .h(px(20.0))
                                    .flex()
                                    .items_center()
                                    .text_meta()
                                    .text_color(colors.ink_3)
                                    .child(format!("{} more", day_entries.len() - 3)),
                            );
                        }
                        cell = cell.child(list);
                    }
                }
                row = row.child(cell);
            }
            grid = grid.child(row);
        }

        let content = div()
            .id("calendar-scroll")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(title)
            .child(month_line)
            .child(weekday_line)
            .child(grid);

        div()
            .id("calendar-view")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .track_focus(&self.focus_handle)
            .child(content)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(weekday(parse_day("2026-12-20").expect("a real day")), 6);
    }
}
