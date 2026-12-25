//! A calendar block drawn as a month, with each day's items and an opened day beneath it.

use std::{cell::Cell, rc::Rc};

use blank_core::{Block, CalendarItem, CalendarItemRow, Json, SheetRef};
use blank_theme::{ActiveTheme, ThemeColors};
use blank_ui::{Button, TextStyles, UI_FONT, icons, ui_font_features};
use gpui::{
    AnyElement, App, BoxShadow, Context, CursorStyle, EventEmitter, FocusHandle, Focusable,
    FontWeight, IntoElement, KeyBinding, KeyDownEvent, Render, ScrollHandle, SharedString,
    Stateful, Subscription, Window, actions, div, prelude::*, px,
};

actions!(
    calendar,
    [
        CalendarLeft,
        CalendarRight,
        CalendarUp,
        CalendarDown,
        CalendarPageUp,
        CalendarPageDown,
        CalendarHome,
        CalendarEnd,
        CalendarEnter,
        CalendarDismiss
    ]
);

/// The weekdays in words, Monday first.
const WEEKDAY_NAMES: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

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
/// The height of one row of a day's items.
const ITEM_HEIGHT: f32 = 36.0;
/// The gap between rows of a day's items.
const ITEM_GAP: f32 = 2.0;
/// The height of one row of an opened day.
const OPENED_ROW_HEIGHT: f32 = 34.0;

/// A day of the calendar's own arithmetic: a real date in the Gregorian calendar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Day {
    year: i32,
    month: u8,
    day: u8,
}

/// Reads a month written `YYYY-MM`.
fn parse_month(value: &str) -> Option<(i32, u8)> {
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

/// The day that is `days` days from 1 January 1970.
fn day_from_days(days: i64) -> Day {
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
fn add_days(day: Day, delta: i64) -> Day {
    day_from_days(days_from_civil(day) + delta)
}

/// The day `delta` months away, keeping its number or taking the month's last day when the
/// month has fewer.
fn shift_month(day: Day, delta: i32) -> Day {
    shift_month_to(day, delta, day.day)
}

/// The day `delta` months away with `day_number` when the month has it, else the month's
/// last day.
fn shift_month_to(day: Day, delta: i32, day_number: u8) -> Day {
    let total = i64::from(day.year) * 12 + i64::from(day.month) - 1 + i64::from(delta);
    let year = total.div_euclid(12) as i32;
    let month = (total.rem_euclid(12) + 1) as u8;
    Day {
        year,
        month,
        day: day_number.min(month_len(year, month)),
    }
}

/// Where a key moves the keys on the month grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeysMove {
    Left,
    Right,
    Up,
    Down,
    PageUp,
    PageDown,
    Home,
    End,
}

/// The day the keys land on from `selected` after `step`, and whether the month turned.
fn move_day(selected: Day, step: KeysMove) -> (Day, bool) {
    let before = (selected.year, selected.month);
    let moved = match step {
        KeysMove::Left => add_days(selected, -1),
        KeysMove::Right => add_days(selected, 1),
        KeysMove::Up => add_days(selected, -7),
        KeysMove::Down => add_days(selected, 7),
        KeysMove::PageUp => shift_month(selected, -1),
        KeysMove::PageDown => shift_month(selected, 1),
        KeysMove::Home => Day { day: 1, ..selected },
        KeysMove::End => Day {
            day: month_len(selected.year, selected.month),
            ..selected
        },
    };
    let turned = (moved.year, moved.month) != before;
    (moved, turned)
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

/// How many rows of items and a `more` line a week's cell holds whole when the grid is
/// `grid_height` high.
fn rows_that_fit(grid_height: f32, weeks: usize) -> usize {
    if weeks == 0 {
        return 0;
    }
    let row_height = (grid_height - 2.0) / weeks as f32;
    let cell_height = row_height - 1.0;
    let list_height = cell_height - 12.0 - 20.0 - 4.0;
    if list_height < ITEM_HEIGHT {
        return 0;
    }
    ((list_height + ITEM_GAP) / (ITEM_HEIGHT + ITEM_GAP)).floor() as usize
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

/// What a calendar tells its owner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CalendarEvent {
    /// Something that opens another sheet was clicked.
    Opened(SheetRef),
    /// The plus on `day` was clicked, asking to add something on that day.
    AddOn {
        /// The day as `YYYY-MM-DD`.
        day: String,
    },
    /// An item was let go on `day`, asking to move it there.
    Moved {
        /// The key of the table row behind the item.
        row: Json,
        /// The day it was let go on, as `YYYY-MM-DD`.
        day: String,
    },
}

/// What is being dragged from a day to another day.
#[derive(Clone)]
struct CalendarDrag {
    row: Json,
    day: Day,
    name: String,
    detail: String,
    opened: bool,
    width: Rc<Cell<f32>>,
}

/// The copy of an item that follows the pointer while it is dragged.
struct DragCopy {
    name: String,
    detail: String,
    opened: bool,
    width: Rc<Cell<f32>>,
}

impl Render for DragCopy {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;
        let face = if self.opened {
            opened_row_block(&self.name, &self.detail, colors).bg(colors.bg)
        } else {
            item_block(&self.name, &self.detail, colors)
        };
        div()
            .font_family(UI_FONT)
            .font_features(ui_font_features())
            .child(face.w(px(self.width.get())).shadow(vec![
                BoxShadow::new(px(0.0), px(7.0), colors.shade).blur_radius(px(20.0)),
            ]))
    }
}

/// The sheet an item opens, when it names both a kind and a key.
fn item_sheet(item: &CalendarItem) -> Option<SheetRef> {
    let kind = item.sheet.as_deref().filter(|kind| !kind.is_empty())?;
    let key = item.key.as_deref().filter(|key| !key.is_empty())?;
    Some(SheetRef {
        kind: kind.to_string(),
        key: key.to_string(),
    })
}

/// One item as drawn in a day's cell, and in its dragged copy.
fn item_block(name: &str, detail: &str, colors: ThemeColors) -> gpui::Div {
    let mut block = div()
        .flex_none()
        .h(px(ITEM_HEIGHT))
        .min_w_0()
        .flex()
        .flex_col()
        .justify_center()
        .px(px(6.0))
        .py(px(1.0))
        .rounded(px(4.0))
        .border_1()
        .border_color(colors.fill)
        .bg(colors.fill)
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_meta()
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.ink)
                .child(name.to_string()),
        );
    if !detail.is_empty() {
        block = block.child(
            div()
                .min_w_0()
                .truncate()
                .text_meta()
                .text_color(colors.soft_on)
                .child(detail.to_string()),
        );
    }
    block
}

/// One row of an opened day as drawn under the month, and in its dragged copy.
fn opened_row_block(name: &str, detail: &str, colors: ThemeColors) -> gpui::Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(16.0))
        .h(px(OPENED_ROW_HEIGHT))
        .border_t_1()
        .border_color(colors.line)
        .text_body()
        .text_color(colors.soft)
        .child(
            div()
                .min_w_0()
                .truncate()
                .flex_grow(1.2)
                .flex_shrink(1.0)
                .flex_basis(gpui::relative(0.0))
                .min_w(px(120.0))
                .text_strong()
                .text_color(colors.ink)
                .child(name.to_string()),
        )
        .child(
            div()
                .min_w_0()
                .truncate()
                .flex_grow(2.4)
                .flex_shrink(1.0)
                .flex_basis(gpui::relative(0.0))
                .child(detail.to_string()),
        )
}

/// The day written `YYYY-MM-DD`.
fn day_text(day: Day) -> String {
    format!("{:04}-{:02}-{:02}", day.year, day.month, day.day)
}

/// The first and last days of the grid of `year` and `month` for `weeks` weeks, each
/// starting on a Monday.
fn grid_span(year: i32, month: u8, weeks: usize) -> (String, String) {
    let first = Day {
        year,
        month,
        day: 1,
    };
    let start = add_days(first, -(first_weekday(year, month) as i64));
    let end = add_days(start, weeks as i64 * 7 - 1);
    (day_text(start), day_text(end))
}

/// The first and last days, as `YYYY-MM-DD`, of the grid of the month `day` falls in,
/// when `day` is a real day.
pub fn month_span(day: &str) -> Option<(String, String)> {
    let day = parse_day(day)?;
    let weeks = weeks_in_month(day.year, day.month);
    Some(grid_span(day.year, day.month, weeks))
}

/// How many minutes into the day a time written as the list writes it is, such as `9:12 am`.
fn time_minutes(text: &str) -> Option<u16> {
    let lower = text.trim().to_ascii_lowercase();
    let (body, afternoon) = match lower.strip_suffix(" am") {
        Some(body) => (body, false),
        None => (lower.strip_suffix(" pm")?, true),
    };
    let (hour, minute) = body.split_once(':')?;
    let hour = hour.trim().parse::<u16>().ok()?;
    let minute = minute.trim().parse::<u16>().ok()?;
    if hour > 12 || minute >= 60 {
        return None;
    }
    let hour = (hour % 12) + if afternoon { 12 } else { 0 };
    Some(hour * 60 + minute)
}

/// Orders a day's rows so rows without a time stay first in their order, and rows with a
/// time follow in the order of their times, keeping the given order on equal times.
pub fn order_items_by_time(items: &mut [CalendarItemRow]) {
    items.sort_by_key(|item| match item.time.as_deref().map(str::trim) {
        Some(time) if !time.is_empty() => (true, time_minutes(time).unwrap_or(u16::MAX)),
        _ => (false, 0),
    });
}

/// The day written as Today's title writes it, such as `Wednesday, December 23`.
fn day_heading(day: Day) -> String {
    format!(
        "{}, {} {}",
        WEEKDAY_NAMES[weekday(day)],
        MONTH_NAMES[usize::from(day.month - 1)],
        day.day
    )
}

/// A calendar block drawn as one month, with its days and items.
pub struct CalendarView {
    title: String,
    entries: Vec<Entry>,
    today: Option<Day>,
    selected: Day,
    opened: Option<Day>,
    row_handles: Vec<FocusHandle>,
    focus_handle: FocusHandle,
    scroll: ScrollHandle,
    /// The height the calendar was laid out at last time, shared with its prepaint listener.
    layout_height: Rc<Cell<Option<f32>>>,
    /// The least number of week rows the calendar shows, when the page's layout gives one.
    weeks: Option<usize>,
    /// The day number chosen before turning months with Page Up or Page Down, kept while
    /// those keys only turn months.
    remembered_day: Option<u8>,
    /// Whether the keyboard was on the calendar or one of its opened day's rows.
    keyboard_inside: bool,
    /// Restores the keyboard when a focused row of the opened day is no longer drawn.
    focus_lost_subscription: Option<Subscription>,
    /// Whether a plus is shown on each day to add something on it.
    add_enabled: bool,
    /// Whether items with a row can be dragged to another day.
    move_enabled: bool,
    /// The row of the item being dragged right now.
    dragging: Option<Json>,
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
            opened: None,
            row_handles: Vec::new(),
            focus_handle: cx.focus_handle().tab_stop(true),
            scroll: ScrollHandle::new(),
            layout_height: Rc::new(Cell::new(None)),
            weeks: None,
            remembered_day: None,
            keyboard_inside: false,
            focus_lost_subscription: None,
            add_enabled: false,
            move_enabled: false,
            dragging: None,
        }
    }

    /// Turns to `month`, written `YYYY-MM`, without turning the stored month, for a picture.
    pub fn show_month(&mut self, month: &str, cx: &mut Context<Self>) {
        let Some((year, month)) = parse_month(month) else {
            return;
        };
        let day = match self.today {
            Some(today) if today.year == year && today.month == month => today,
            Some(today) => Day {
                year,
                month,
                day: today.day.min(month_len(year, month)),
            },
            None => Day {
                year,
                month,
                day: 1,
            },
        };
        if (self.selected.year, self.selected.month) != (year, month) {
            self.selected = day;
            self.opened = None;
            cx.notify();
        }
    }

    /// Turns dragging an item to another day on or off.
    pub fn set_move_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if self.move_enabled != enabled {
            self.move_enabled = enabled;
            cx.notify();
        }
    }

    /// Turns the plusses that add something on a day on or off.
    pub fn set_add_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if self.add_enabled != enabled {
            self.add_enabled = enabled;
            cx.notify();
        }
    }

    /// A small plus that asks to add something on `day`.
    fn add_plus(
        &self,
        id: String,
        day: Day,
        colors: ThemeColors,
        cx: &mut Context<Self>,
    ) -> Stateful<gpui::Div> {
        let day_name = day_text(day);
        let icon_id = format!("{id}-icon");
        div()
            .id(id)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .on_click(cx.listener(move |_, _, _, cx| {
                cx.stop_propagation();
                cx.emit(CalendarEvent::AddOn {
                    day: day_name.clone(),
                });
            }))
            .child(
                gpui::svg()
                    .data(icons::PLUS)
                    .id(icon_id)
                    .flex_none()
                    .size(px(14.0))
                    .text_color(colors.soft)
                    .hover(move |style| style.text_color(colors.ink)),
            )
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

    /// Sets the least number of week rows the calendar shows, when the page's layout gives
    /// one.
    pub fn set_weeks(&mut self, weeks: Option<usize>) {
        self.weeks = weeks;
    }

    /// The first and last days, as `YYYY-MM-DD`, of the grid the shown month covers.
    pub fn shown_span(&self) -> (String, String) {
        let year = self.selected.year;
        let month = self.selected.month;
        let weeks = weeks_in_month(year, month).max(self.weeks.unwrap_or(0));
        grid_span(year, month, weeks)
    }

    /// Turns to the month `delta` months away, keeping the keys on the same day number or
    /// on the month's last day when it has fewer. Turning closes an opened day.
    fn turn_month(&mut self, delta: i32, window: &mut Window, cx: &mut Context<Self>) {
        self.remembered_day = None;
        let moved = shift_month(self.selected, delta);
        if (moved.year, moved.month) != (self.selected.year, self.selected.month) {
            self.selected = moved;
            self.opened = None;
            window.focus(&self.focus_handle, cx);
            cx.notify();
        }
    }

    /// Shows today's month and puts the keys on today. Turning to another month closes an
    /// opened day.
    fn go_today(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(today) = self.today else {
            return;
        };
        self.remembered_day = None;
        let turned = (today.year, today.month) != (self.selected.year, self.selected.month);
        if today != self.selected || turned {
            self.selected = today;
            if turned {
                self.opened = None;
            }
            window.focus(&self.focus_handle, cx);
            cx.notify();
        }
    }

    /// Opens `day` under the grid and puts the keys on it.
    fn open_day(&mut self, day: Day, window: &mut Window, cx: &mut Context<Self>) {
        self.selected = day;
        self.opened = Some(day);
        self.remembered_day = None;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    /// Closes the opened day.
    fn close_opened(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.opened.take().is_some() {
            window.focus(&self.focus_handle, cx);
            cx.notify();
        }
    }

    /// Takes a click on `day`'s cell: opens the day, or closes it when it is the opened one.
    fn click_day(&mut self, day: Day, window: &mut Window, cx: &mut Context<Self>) {
        if self.opened == Some(day) {
            self.close_opened(window, cx);
        } else {
            self.open_day(day, window, cx);
        }
    }

    /// Closes the opened day with Esc, or lets the window have Esc when no day is open. Esc
    /// while dragging cancels the drag and does nothing else.
    fn on_dismiss(&mut self, _: &CalendarDismiss, window: &mut Window, cx: &mut Context<Self>) {
        if self.dragging.is_some() {
            cx.stop_active_drag(window);
            self.dragging = None;
            cx.notify();
        } else if self.opened.is_some() {
            self.close_opened(window, cx);
        } else {
            cx.propagate();
        }
    }

    /// Moves the keys by `step`, turning to another month when they cross the month's edge.
    /// Turning closes an opened day and puts the keyboard back on the calendar. Page Up
    /// and Page Down remember the day number across turns; every other move forgets it.
    fn move_keys(&mut self, step: KeysMove, window: &mut Window, cx: &mut Context<Self>) {
        let (moved, turned) = match step {
            KeysMove::PageUp | KeysMove::PageDown => {
                let day_number = self.remembered_day.unwrap_or(self.selected.day);
                let delta = if matches!(step, KeysMove::PageUp) {
                    -1
                } else {
                    1
                };
                let moved = shift_month_to(self.selected, delta, day_number);
                let before = (self.selected.year, self.selected.month);
                self.remembered_day = Some(day_number);
                (moved, (moved.year, moved.month) != before)
            }
            _ => {
                self.remembered_day = None;
                move_day(self.selected, step)
            }
        };
        self.selected = moved;
        if turned {
            self.opened = None;
        }
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn on_left(&mut self, _: &CalendarLeft, window: &mut Window, cx: &mut Context<Self>) {
        self.move_keys(KeysMove::Left, window, cx);
    }

    fn on_right(&mut self, _: &CalendarRight, window: &mut Window, cx: &mut Context<Self>) {
        self.move_keys(KeysMove::Right, window, cx);
    }

    fn on_up(&mut self, _: &CalendarUp, window: &mut Window, cx: &mut Context<Self>) {
        self.move_keys(KeysMove::Up, window, cx);
    }

    fn on_down(&mut self, _: &CalendarDown, window: &mut Window, cx: &mut Context<Self>) {
        self.move_keys(KeysMove::Down, window, cx);
    }

    fn on_page_up(&mut self, _: &CalendarPageUp, window: &mut Window, cx: &mut Context<Self>) {
        self.move_keys(KeysMove::PageUp, window, cx);
    }

    fn on_page_down(&mut self, _: &CalendarPageDown, window: &mut Window, cx: &mut Context<Self>) {
        self.move_keys(KeysMove::PageDown, window, cx);
    }

    fn on_home(&mut self, _: &CalendarHome, window: &mut Window, cx: &mut Context<Self>) {
        self.move_keys(KeysMove::Home, window, cx);
    }

    fn on_end(&mut self, _: &CalendarEnd, window: &mut Window, cx: &mut Context<Self>) {
        self.move_keys(KeysMove::End, window, cx);
    }

    /// Opens the day the keys are on, or closes it when it is the opened one. On a focused
    /// row of the opened day, opens the row's sheet.
    fn on_enter(&mut self, _: &CalendarEnter, window: &mut Window, cx: &mut Context<Self>) {
        let opened_rows = self.opened.map_or(0, |day| {
            self.entries.iter().filter(|entry| entry.day == day).count()
        });
        if let Some(index) = self
            .row_handles
            .iter()
            .take(opened_rows)
            .position(|handle| handle.is_focused(window))
        {
            if let Some(sheet) = self.opened_sheet(index) {
                cx.emit(CalendarEvent::Opened(sheet));
            }
            return;
        }
        if self.opened == Some(self.selected) {
            self.opened = None;
        } else {
            self.opened = Some(self.selected);
        }
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    /// Moves the keyboard between the calendar and the rows of the opened day.
    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key.as_str() != "tab" {
            return;
        }
        cx.stop_propagation();
        if event.keystroke.modifiers.shift {
            window.focus_prev(cx);
        } else {
            window.focus_next(cx);
        }
    }

    /// The sheet opened by the row at `row_index` of the opened day, when it has one.
    fn opened_sheet(&self, row_index: usize) -> Option<SheetRef> {
        let opened = self.opened?;
        self.entries
            .iter()
            .filter(|entry| entry.day == opened)
            .nth(row_index)
            .and_then(|entry| item_sheet(&entry.item))
    }
}

impl Focusable for CalendarView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl EventEmitter<CalendarEvent> for CalendarView {}

impl Render for CalendarView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.dragging.is_some() && !cx.has_active_drag() {
            self.dragging = None;
        }
        if self.dragging.is_some() && cx.active_drag_cursor_style() != Some(CursorStyle::ClosedHand)
        {
            cx.set_active_drag_cursor_style(CursorStyle::ClosedHand, _window);
        }
        self.keyboard_inside = self.focus_handle.is_focused(_window)
            || self
                .row_handles
                .iter()
                .any(|handle| handle.is_focused(_window));
        if self.focus_lost_subscription.is_none() {
            self.focus_lost_subscription = Some(cx.on_focus_lost(_window, |this, window, cx| {
                if !this.keyboard_inside {
                    return;
                }
                let Some(opened) = this.opened else {
                    return;
                };
                let rows = this
                    .entries
                    .iter()
                    .filter(|entry| entry.day == opened)
                    .count();
                if rows == 0 {
                    window.focus(&this.focus_handle, cx);
                } else if let Some(handle) = this.row_handles.get(rows - 1) {
                    window.focus(handle, cx);
                }
            }));
        }
        let colors = cx.theme().colors;
        let calendar_id = cx.entity_id().as_non_zero_u64().get();
        let year = self.selected.year;
        let month = self.selected.month;
        let len = month_len(year, month);
        let first = first_weekday(year, month);
        let weeks = weeks_in_month(year, month).max(self.weeks.unwrap_or(0));
        let min_grid_height = weeks as f32 * MIN_WEEK_HEIGHT + 2.0;
        let layout_height = self
            .layout_height
            .get()
            .unwrap_or_else(|| f32::from(_window.viewport_size().height));
        let opened_height = match self.opened {
            None => 0.0,
            Some(day) => match self.entries.iter().filter(|entry| entry.day == day).count() {
                0 => 16.0 + 18.0 + 8.0 + 18.0,
                rows => 16.0 + 18.0 + 8.0 + OPENED_ROW_HEIGHT * rows as f32,
            },
        };
        // The title, month line and weekday line take 80 above the grid.
        let grid_height = (layout_height - 80.0 - opened_height).max(min_grid_height);
        let row_capacity = rows_that_fit(grid_height, weeks);

        let title = div()
            .flex_none()
            .truncate()
            .text_strong()
            .text_color(colors.ink)
            .child(self.title.clone());

        let today_button = Button::new("calendar-today", "Today")
            .plain()
            .on_click(cx.listener(|this, _, window, cx| this.go_today(window, cx)));
        let previous_button = Button::new("calendar-previous-month", "")
            .plain()
            .icon_only(icons::CHEVRON_LEFT)
            .on_click(cx.listener(|this, _, window, cx| this.turn_month(-1, window, cx)));
        let next_button = Button::new("calendar-next-month", "")
            .plain()
            .icon_only(icons::CHEVRON_RIGHT)
            .on_click(cx.listener(|this, _, window, cx| this.turn_month(1, window, cx)));

        let month_line = div()
            .flex_none()
            .mt(px(8.0))
            .h(px(32.0))
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_strong()
                    .text_color(colors.ink)
                    .child(format!("{} {}", MONTH_NAMES[usize::from(month - 1)], year)),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(8.0))
                    .child(today_button)
                    .child(previous_button)
                    .child(next_button),
            );

        let weekday_line = div()
            .flex_none()
            .h(px(22.0))
            .border_b_1()
            .border_color(colors.edge)
            .flex()
            .items_center()
            .children(WEEKDAY_SHORT.into_iter().map(|name| {
                div()
                    .flex_1()
                    .min_w_0()
                    .pl(px(6.0))
                    .text_meta()
                    .text_color(colors.soft)
                    .child(name)
            }));

        let mut grid = div()
            .id("calendar-grid")
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(min_grid_height));

        for week in 0..weeks {
            let mut row = div()
                .flex()
                .flex_1()
                .min_h(px(MIN_WEEK_HEIGHT))
                .when(week + 1 < weeks, |this| {
                    this.border_b_1().border_color(colors.line)
                });
            for column in 0..7 {
                let index = week * 7 + column;
                let day_number = index as isize - first as isize + 1;
                let inside = day_number >= 1 && day_number <= isize::from(len);
                let mut cell = div()
                    .id(("calendar-cell", index))
                    .relative()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .when(!inside, |this| this.bg(colors.shut))
                    .when(column < 6, |this| {
                        this.child(
                            div()
                                .absolute()
                                .top_0()
                                .right_0()
                                .h_full()
                                .w(px(1.0))
                                .bg(colors.line),
                        )
                    });
                if inside {
                    let day = Day {
                        year,
                        month,
                        day: day_number as u8,
                    };
                    let is_today = self.today == Some(day);
                    let is_selected = self.selected == day;
                    let is_opened = self.opened == Some(day);
                    let mut inner = div()
                        .id(("calendar-cell-content", index))
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .min_h_0()
                        .overflow_hidden()
                        .p(px(6.0))
                        .cursor_pointer()
                        .when(is_opened || is_selected, |this| {
                            this.bg(colors.pick).rounded(px(6.0))
                        })
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.click_day(day, window, cx);
                        }))
                        .child(
                            div()
                                .flex_none()
                                .self_start()
                                .flex()
                                .items_center()
                                .justify_center()
                                .h(px(17.0))
                                .text_size(px(12.0))
                                .line_height(px(17.0))
                                .font_weight(FontWeight::NORMAL)
                                .text_color(colors.soft)
                                .when(is_today, |this| {
                                    this.px(px(5.0))
                                        .rounded(px(4.0))
                                        .bg(colors.now)
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(colors.on)
                                })
                                .child(day.day.to_string()),
                        );
                    if self.add_enabled {
                        let group =
                            SharedString::from(format!("calendar-day-{calendar_id}-{index}"));
                        inner = inner.group(group.clone()).child(
                            self.add_plus(
                                format!("calendar-day-add-{calendar_id}-{index}"),
                                day,
                                colors,
                                cx,
                            )
                            .absolute()
                            .top(px(3.0))
                            .right(px(3.0))
                            .size(px(20.0))
                            .opacity(0.0)
                            .group_hover(group, |style| style.opacity(1.0)),
                        );
                    }
                    let day_entries: Vec<&Entry> = self
                        .entries
                        .iter()
                        .filter(|entry| entry.day == day)
                        .collect();
                    if row_capacity > 0 && !day_entries.is_empty() {
                        let total = day_entries.len();
                        let shown = if total <= row_capacity {
                            total
                        } else {
                            row_capacity.saturating_sub(1)
                        };
                        let mut list = div()
                            .mt(px(4.0))
                            .flex()
                            .flex_col()
                            .flex_none()
                            .gap(px(ITEM_GAP))
                            .min_w_0()
                            .min_h_0();
                        for (slot, entry) in day_entries.iter().take(shown).enumerate() {
                            let sheet = item_sheet(&entry.item);
                            let movable = self.move_enabled && entry.item.row.is_some();
                            let faint = self.dragging.is_some() && self.dragging == entry.item.row;
                            let mut block =
                                item_block(&entry.item.name, &entry.item.detail, colors)
                                    .id((
                                        gpui::ElementId::from(("calendar-item", index)),
                                        slot.to_string(),
                                    ))
                                    .hover(move |style| style.border_color(colors.edge))
                                    .when(faint, |this| this.opacity(0.4));
                            if let Some(sheet) = sheet {
                                if !movable {
                                    block = block.cursor_pointer();
                                }
                                block = block.on_click(cx.listener(move |_, _, _, cx| {
                                    cx.stop_propagation();
                                    cx.emit(CalendarEvent::Opened(sheet.clone()));
                                }));
                            }
                            let element: AnyElement = if movable {
                                let row = entry.item.row.clone().expect("an item with a row");
                                let width = Rc::new(Cell::new(0.0));
                                let measure = width.clone();
                                let entity = cx.entity().downgrade();
                                let drag = CalendarDrag {
                                    row,
                                    day,
                                    name: entry.item.name.clone(),
                                    detail: entry.item.detail.clone(),
                                    opened: false,
                                    width: width.clone(),
                                };
                                div()
                                    .flex_none()
                                    .min_w_0()
                                    .on_children_prepainted(move |children, _, _| {
                                        if let Some(bounds) = children.first() {
                                            measure.set(f32::from(bounds.size.width));
                                        }
                                    })
                                    .child(block.cursor_grab().on_drag(
                                        drag,
                                        move |drag: &CalendarDrag, _, window, cx| {
                                            let _ = entity.update(cx, |this, cx| {
                                                this.dragging = Some(drag.row.clone());
                                                window.focus(&this.focus_handle, cx);
                                                cx.notify();
                                            });
                                            let name = drag.name.clone();
                                            let detail = drag.detail.clone();
                                            let opened = drag.opened;
                                            let width = drag.width.clone();
                                            cx.new(|_| DragCopy {
                                                name,
                                                detail,
                                                opened,
                                                width,
                                            })
                                        },
                                    ))
                                    .into_any_element()
                            } else {
                                block.into_any_element()
                            };
                            list = list.child(element);
                        }
                        if total > shown {
                            list = list.child(
                                div()
                                    .flex_none()
                                    .h(px(ITEM_HEIGHT))
                                    .flex()
                                    .items_center()
                                    .text_meta()
                                    .text_color(colors.soft)
                                    .child(format!("{} more", total - shown)),
                            );
                        }
                        inner = inner.child(list);
                    }
                    if self.move_enabled {
                        cell =
                            cell.on_drop(cx.listener(move |this, drag: &CalendarDrag, _, cx| {
                                if drag.day != day {
                                    cx.emit(CalendarEvent::Moved {
                                        row: drag.row.clone(),
                                        day: day_text(day),
                                    });
                                }
                                this.dragging = None;
                                cx.notify();
                            }));
                    }
                    cell = cell.child(inner);
                    if self.move_enabled {
                        let focus = colors.focus;
                        cell = cell.child(
                            div()
                                .absolute()
                                .top_0()
                                .left_0()
                                .size_full()
                                .drag_over::<CalendarDrag>(move |style, drag, _, _| {
                                    if drag.day != day {
                                        style.border_2().border_color(focus)
                                    } else {
                                        style
                                    }
                                }),
                        );
                    }
                }
                row = row.child(cell);
            }
            grid = grid.child(row);
        }

        let mut content = div()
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

        if let Some(opened) = self.opened {
            let rows: Vec<&Entry> = self
                .entries
                .iter()
                .filter(|entry| entry.day == opened)
                .collect();
            while self.row_handles.len() < rows.len() {
                let index = self.row_handles.len();
                let opens = item_sheet(&rows[index].item).is_some();
                self.row_handles.push(cx.focus_handle().tab_stop(opens));
            }
            for (index, entry) in rows.iter().enumerate() {
                let opens = item_sheet(&entry.item).is_some();
                if self.row_handles[index].tab_stop != opens {
                    self.row_handles[index] = self.row_handles[index].clone().tab_stop(opens);
                }
            }
            let header = if self.add_enabled {
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_strong()
                                    .text_color(colors.ink)
                                    .child(day_heading(opened)),
                            )
                            .child(
                                div()
                                    .text_meta()
                                    .text_color(colors.soft)
                                    .child(rows.len().to_string()),
                            ),
                    )
                    .child(
                        self.add_plus(
                            format!("calendar-add-opened-{calendar_id}"),
                            opened,
                            colors,
                            cx,
                        )
                        .size(px(18.0)),
                    )
            } else {
                div()
                    .flex()
                    .items_baseline()
                    .gap(px(6.0))
                    .cursor_pointer()
                    .child(
                        div()
                            .text_strong()
                            .text_color(colors.ink)
                            .child(day_heading(opened)),
                    )
                    .child(
                        div()
                            .text_meta()
                            .text_color(colors.soft)
                            .child(rows.len().to_string()),
                    )
            };
            let mut section = div()
                .id("calendar-opened-day")
                .flex_none()
                .flex()
                .flex_col()
                .mt(px(16.0))
                .child(header);
            if rows.is_empty() {
                section = section.child(
                    div()
                        .mt(px(8.0))
                        .text_body()
                        .text_color(colors.soft)
                        .child("Nothing on this day."),
                );
            } else {
                for (row_index, entry) in rows.iter().enumerate() {
                    let sheet = item_sheet(&entry.item);
                    let movable = self.move_enabled && entry.item.row.is_some();
                    let faint = self.dragging.is_some() && self.dragging == entry.item.row;
                    let mut row = opened_row_block(&entry.item.name, &entry.item.detail, colors)
                        .id(("calendar-opened-row", row_index))
                        .when(row_index == 0, |this| this.mt(px(8.0)))
                        .when(faint, |this| this.opacity(0.4));
                    let handle = self.row_handles[row_index].clone();
                    row = row
                        .track_focus(&handle)
                        .on_key_down(cx.listener(Self::key_down));
                    if let Some(sheet) = sheet {
                        if !movable {
                            row = row.cursor_pointer();
                        }
                        row = row
                            .hover(move |style| style.bg(colors.hover))
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.stop_propagation();
                                cx.emit(CalendarEvent::Opened(sheet.clone()));
                            }));
                    }
                    let element: AnyElement = if movable {
                        let row_value = entry.item.row.clone().expect("an item with a row");
                        let width = Rc::new(Cell::new(0.0));
                        let measure = width.clone();
                        let entity = cx.entity().downgrade();
                        let drag = CalendarDrag {
                            row: row_value,
                            day: opened,
                            name: entry.item.name.clone(),
                            detail: entry.item.detail.clone(),
                            opened: true,
                            width: width.clone(),
                        };
                        div()
                            .flex_none()
                            .min_w_0()
                            .on_children_prepainted(move |children, _, _| {
                                if let Some(bounds) = children.first() {
                                    measure.set(f32::from(bounds.size.width));
                                }
                            })
                            .child(row.cursor_grab().on_drag(
                                drag,
                                move |drag: &CalendarDrag, _, window, cx| {
                                    let _ = entity.update(cx, |this, cx| {
                                        this.dragging = Some(drag.row.clone());
                                        window.focus(&this.focus_handle, cx);
                                        cx.notify();
                                    });
                                    let name = drag.name.clone();
                                    let detail = drag.detail.clone();
                                    let opened = drag.opened;
                                    let width = drag.width.clone();
                                    cx.new(|_| DragCopy {
                                        name,
                                        detail,
                                        opened,
                                        width,
                                    })
                                },
                            ))
                            .into_any_element()
                    } else {
                        row.into_any_element()
                    };
                    section = section.child(element);
                }
            }
            content = content.child(section);
        }

        let layout_height = self.layout_height.clone();
        div()
            .on_children_prepainted(move |children, window, cx| {
                let Some(bounds) = children.first() else {
                    return;
                };
                let height = f32::from(bounds.size.height);
                let changed = layout_height
                    .get()
                    .is_none_or(|old| (old - height).abs() > 0.01);
                layout_height.set(Some(height));
                if changed {
                    window.defer(cx, |window, _cx| window.refresh());
                }
            })
            .id("calendar-view")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .key_context("Calendar")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::on_left))
            .on_action(cx.listener(Self::on_right))
            .on_action(cx.listener(Self::on_up))
            .on_action(cx.listener(Self::on_down))
            .on_action(cx.listener(Self::on_page_up))
            .on_action(cx.listener(Self::on_page_down))
            .on_action(cx.listener(Self::on_home))
            .on_action(cx.listener(Self::on_end))
            .on_action(cx.listener(Self::on_enter))
            .on_action(cx.listener(Self::on_dismiss))
            .on_key_down(cx.listener(Self::key_down))
            .child(content)
    }
}

/// Registers the calendar's key bindings under the key context `Calendar`. Call once at
/// start-up.
pub fn bind_calendar_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("left", CalendarLeft, Some("Calendar")),
        KeyBinding::new("right", CalendarRight, Some("Calendar")),
        KeyBinding::new("up", CalendarUp, Some("Calendar")),
        KeyBinding::new("down", CalendarDown, Some("Calendar")),
        KeyBinding::new("pageup", CalendarPageUp, Some("Calendar")),
        KeyBinding::new("pagedown", CalendarPageDown, Some("Calendar")),
        KeyBinding::new("home", CalendarHome, Some("Calendar")),
        KeyBinding::new("end", CalendarEnd, Some("Calendar")),
        KeyBinding::new("enter", CalendarEnter, Some("Calendar")),
        KeyBinding::new("escape", CalendarDismiss, Some("Calendar")),
    ]);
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

    #[test]
    fn a_month_span_covers_the_whole_grid_from_monday_to_sunday() {
        assert_eq!(
            month_span("2026-12-20"),
            Some(("2026-11-30".to_string(), "2027-01-03".to_string()))
        );
        assert_eq!(
            month_span("2027-02-10"),
            Some(("2027-02-01".to_string(), "2027-02-28".to_string()))
        );
        assert_eq!(
            month_span("2026-11-01"),
            Some(("2026-10-26".to_string(), "2026-12-06".to_string()))
        );
        assert_eq!(month_span("not a day"), None);
    }

    #[test]
    fn rows_with_a_time_follow_rows_without_one_in_time_order() {
        let row = |name: &str, time: Option<&str>| CalendarItemRow {
            day: "2026-12-20".to_string(),
            time: time.map(str::to_string),
            name: name.to_string(),
            detail: String::new(),
            row_key: None,
            opens: None,
        };
        let mut items = vec![
            row("a", None),
            row("b", Some("9:12 am")),
            row("c", Some("2:00 pm")),
            row("d", None),
            row("e", Some("9:12 am")),
            row("f", Some("12:00 pm")),
            row("g", Some("12:05 am")),
        ];
        order_items_by_time(&mut items);
        let names: Vec<&str> = items.iter().map(|item| item.name.as_str()).collect();
        assert_eq!(names, ["a", "d", "g", "b", "e", "f", "c"]);
    }

    #[test]
    fn the_keys_move_by_a_day_and_a_week_and_turn_at_the_edges() {
        let (moved, turned) = move_day(day("2026-12-31"), KeysMove::Right);
        assert_eq!(moved, day("2027-01-01"));
        assert!(turned);
        let (moved, turned) = move_day(day("2026-12-01"), KeysMove::Left);
        assert_eq!(moved, day("2026-11-30"));
        assert!(turned);
        let (moved, turned) = move_day(day("2026-12-03"), KeysMove::Up);
        assert_eq!(moved, day("2026-11-26"));
        assert!(turned);
        let (moved, turned) = move_day(day("2027-01-31"), KeysMove::PageDown);
        assert_eq!(moved, day("2027-02-28"));
        assert!(turned);
        let (moved, turned) = move_day(day("2026-12-20"), KeysMove::Down);
        assert_eq!(moved, day("2026-12-27"));
        assert!(!turned);
        assert_eq!(
            move_day(day("2026-12-20"), KeysMove::Home).0,
            day("2026-12-01")
        );
        assert_eq!(
            move_day(day("2026-12-20"), KeysMove::End).0,
            day("2026-12-31")
        );
        assert_eq!(
            move_day(day("2026-12-20"), KeysMove::PageUp).0,
            day("2026-11-20")
        );
    }
}
