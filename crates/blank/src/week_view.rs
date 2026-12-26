//! A week of a calendar drawn with the hours down the side.

use blank_core::{Json, SheetRef};
use blank_theme::{ActiveTheme, ThemeColors};
use blank_ui::{Button, Scrollbar, TextStyles, icons};
use gpui::{
    AnyView, App, Context, EventEmitter, FocusHandle, Focusable, FontWeight, Render, ScrollHandle,
    Window, div, point, prelude::*, px,
};

use crate::days::{Day, MONTH_NAMES, WEEKDAY_SHORT, add_days, day_text, parse_day, weekday};

/// The width of the hours gutter at the left of the week.
const GUTTER_WIDTH: f32 = 56.0;
/// The room kept at the right for the thin scrollbar.
const SCROLLBAR_ROOM: f32 = 10.0;
/// The height of one bar in the all-day line.
const ALL_DAY_BAR_HEIGHT: f32 = 22.0;
const HOUR_HEIGHT: f32 = 48.0;
const HOURS: usize = 24;
const INITIAL_HOUR: u16 = 7;

/// One item of a week.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WeekItem {
    pub row: Option<Json>,
    pub name: String,
    pub detail: String,
    /// The day as `YYYY-MM-DD`.
    pub day: String,
    /// Minutes after midnight, when it has a time of day.
    pub minute: Option<u16>,
    /// The time as the list writes it, such as `9:12 am`.
    pub time: Option<String>,
    /// The day it ends, as `YYYY-MM-DD`, when it lasts longer than a day.
    pub end_day: Option<String>,
    pub end_minute: Option<u16>,
    /// What a click opens.
    pub opens: Option<SheetRef>,
}

/// What a week tells its owner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WeekEvent {
    Opened(SheetRef),
    AddAt {
        day: String,
        minute: Option<u16>,
    },
    Moved {
        row: Json,
        day: String,
        minute: Option<u16>,
    },
    Stretched {
        row: Json,
        end_day: String,
        end_minute: u16,
    },
    Shown {
        first_day: String,
        last_day: String,
    },
}

/// The week of `day`, starting on its Monday.
fn monday_of(day: Day) -> Day {
    add_days(day, -(weekday(day) as i64))
}

/// A month in three letters, such as `Dec`.
fn month_short(month: u8) -> &'static str {
    &MONTH_NAMES[usize::from(month - 1)][..3]
}

fn hour_words(hour: u8) -> String {
    let suffix = if hour < 12 { "am" } else { "pm" };
    let shown = match hour % 12 {
        0 => 12,
        other => other,
    };
    format!("{shown} {suffix}")
}

/// The hour the hours open at: 7, or the week's earliest timed item when earlier.
fn initial_hour(items: &[WeekItem], monday: Day) -> u16 {
    let sunday = add_days(monday, 6);
    let mut earliest = None;
    for item in items {
        let Some(day) = parse_day(&item.day) else {
            continue;
        };
        if day < monday || day > sunday {
            continue;
        }
        let Some(minute) = item.minute else {
            continue;
        };
        if item
            .end_day
            .as_deref()
            .and_then(parse_day)
            .is_some_and(|end| end > day)
        {
            continue;
        }
        let minute = minute.min(1439);
        earliest = Some(earliest.map_or(minute, |earlier: u16| earlier.min(minute)));
    }
    earliest.map_or(INITIAL_HOUR, |minute| (minute / 60).min(INITIAL_HOUR))
}

/// The shown week in words, such as `Dec 21 to 27, 2026`.
fn week_words(monday: Day) -> String {
    let sunday = add_days(monday, 6);
    let (a, b) = (monday, sunday);
    if a.year == b.year && a.month == b.month {
        format!(
            "{} {} to {}, {}",
            month_short(a.month),
            a.day,
            b.day,
            a.year
        )
    } else if a.year == b.year {
        format!(
            "{} {} to {} {}, {}",
            month_short(a.month),
            a.day,
            month_short(b.month),
            b.day,
            a.year
        )
    } else {
        format!(
            "{} {}, {} to {} {}, {}",
            month_short(a.month),
            a.day,
            a.year,
            month_short(b.month),
            b.day,
            b.year
        )
    }
}

/// A week drawn with its days across and its hours down.
pub struct WeekView {
    /// The keyboard's handle on the week.
    focus_handle: FocusHandle,
    /// Today's day, when it can be read.
    today: Option<Day>,
    /// The Monday of the shown week.
    monday: Day,
    /// The items the week draws.
    items: Vec<WeekItem>,
    scroll: ScrollHandle,
    /// A small view to stand left of `Today` in the heading.
    heading_switch: Option<AnyView>,
}

impl WeekView {
    /// Makes a view of the week of `today`, showing `items`. `today` is written
    /// `YYYY-MM-DD`.
    pub fn new(today: &str, items: Vec<WeekItem>, cx: &mut Context<Self>) -> Self {
        let today = parse_day(today);
        let anchor = today
            .or_else(|| items.iter().find_map(|item| parse_day(&item.day)))
            .unwrap_or(Day {
                year: 1970,
                month: 1,
                day: 1,
            });
        let monday = monday_of(anchor);
        let scroll = ScrollHandle::new();
        scroll.set_offset(point(
            px(0.0),
            px(-(initial_hour(&items, monday) as f32 * HOUR_HEIGHT)),
        ));
        Self {
            focus_handle: cx.focus_handle().tab_stop(true),
            today,
            monday,
            items,
            scroll,
            heading_switch: None,
        }
    }

    /// Puts a small view left of `Today` in the heading, or takes it away.
    pub fn set_heading_switch(&mut self, switch: Option<AnyView>, cx: &mut Context<Self>) {
        if self.heading_switch != switch {
            self.heading_switch = switch;
            cx.notify();
        }
    }

    /// Gives the view the items it shows next, and forgets where a moved item was put.
    pub fn set_items(&mut self, items: Vec<WeekItem>, cx: &mut Context<Self>) {
        self.items = items;
        cx.notify();
    }

    /// The first and last days, as `YYYY-MM-DD`, of the shown week.
    pub fn shown_span(&self) -> (String, String) {
        (day_text(self.monday), day_text(add_days(self.monday, 6)))
    }

    /// Shows the week that `day` falls in, written `YYYY-MM-DD`.
    pub fn show_week(&mut self, day: &str, cx: &mut Context<Self>) {
        if let Some(day) = parse_day(day) {
            self.set_monday(monday_of(day), cx);
        }
    }

    /// Shows `monday`'s week, telling the owner when it changed.
    fn set_monday(&mut self, monday: Day, cx: &mut Context<Self>) -> bool {
        if monday == self.monday {
            return false;
        }
        self.monday = monday;
        let (first_day, last_day) = self.shown_span();
        cx.emit(WeekEvent::Shown {
            first_day,
            last_day,
        });
        cx.notify();
        true
    }

    /// Turns the shown week by `delta` weeks.
    fn turn_week(&mut self, delta: i64, window: &mut Window, cx: &mut Context<Self>) {
        let monday = add_days(self.monday, delta * 7);
        self.set_monday(monday, cx);
        window.focus(&self.focus_handle, cx);
    }

    /// Shows the week with today in it.
    fn go_today(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(today) = self.today else {
            return;
        };
        if self.set_monday(monday_of(today), cx) {
            window.focus(&self.focus_handle, cx);
        }
    }

    /// The day heads: each weekday's short name and the day's number.
    fn day_heads(&self, colors: ThemeColors) -> gpui::Div {
        let mut heads = div()
            .flex_none()
            .h(px(26.0))
            .flex()
            .items_center()
            .border_b_1()
            .border_color(colors.edge)
            .pr(px(SCROLLBAR_ROOM))
            .child(div().flex_none().w(px(GUTTER_WIDTH)));
        for (index, short) in WEEKDAY_SHORT.iter().enumerate() {
            let day = add_days(self.monday, index as i64);
            let is_today = self.today == Some(day);
            heads = heads.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .px(px(6.0))
                    .text_meta()
                    .text_color(colors.soft)
                    .child(*short)
                    .child(
                        div()
                            .when(is_today, |this| {
                                this.px(px(4.0))
                                    .rounded(px(4.0))
                                    .bg(colors.now)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(colors.on)
                            })
                            .child(day.day.to_string()),
                    ),
            );
        }
        heads
    }

    /// The all-day line under the day heads.
    fn all_day_line(&self, colors: ThemeColors) -> gpui::Div {
        div()
            .flex_none()
            .h(px(ALL_DAY_BAR_HEIGHT))
            .flex()
            .items_center()
            .border_b_1()
            .border_color(colors.line)
            .pr(px(SCROLLBAR_ROOM))
            .child(
                div()
                    .flex_none()
                    .w(px(GUTTER_WIDTH))
                    .px(px(6.0))
                    .text_meta()
                    .text_color(colors.soft)
                    .child("All day"),
            )
            .child(div().flex_1())
    }

    /// The grid of 24 hours across the seven days, with the hours in the gutter.
    fn hours_view(&self, colors: ThemeColors) -> gpui::Div {
        let height = HOURS as f32 * HOUR_HEIGHT;
        let mut gutter = div().relative().flex_none().w(px(GUTTER_WIDTH)).h_full();
        for hour in 1..HOURS as u8 {
            gutter = gutter.child(
                div()
                    .absolute()
                    .top(px(f32::from(hour) * HOUR_HEIGHT + 3.0))
                    .right(px(6.0))
                    .text_meta()
                    .text_color(colors.soft)
                    .child(hour_words(hour)),
            );
        }
        for hour in 0..HOURS as u8 {
            gutter = gutter.child(
                div()
                    .absolute()
                    .top(px(f32::from(hour) * HOUR_HEIGHT))
                    .left_0()
                    .right_0()
                    .h(px(1.0))
                    .bg(colors.line),
            );
        }
        let mut grid = div()
            .relative()
            .flex()
            .h(px(height))
            .w_full()
            .pr(px(SCROLLBAR_ROOM))
            .child(gutter);
        for (index, _) in WEEKDAY_SHORT.iter().enumerate() {
            let day = add_days(self.monday, index as i64);
            let is_today = self.today == Some(day);
            let mut column = div()
                .relative()
                .flex_1()
                .min_w_0()
                .h_full()
                .when(is_today, |this| this.bg(colors.pick));
            if index > 0 {
                column = column.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .h_full()
                        .w(px(1.0))
                        .bg(colors.line),
                );
            }
            for hour in 0..HOURS as u8 {
                column = column.child(
                    div()
                        .absolute()
                        .top(px(f32::from(hour) * HOUR_HEIGHT))
                        .left_0()
                        .right_0()
                        .h(px(1.0))
                        .bg(colors.line),
                );
            }
            grid = grid.child(column);
        }
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(
                div()
                    .id("week-hours")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(grid),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .right_0()
                    .h_full()
                    .w(px(SCROLLBAR_ROOM))
                    .child(Scrollbar::vertical("week-hours-scrollbar", &self.scroll)),
            )
    }

    /// The heading line: the week in words, and Today with the two arrows.
    fn heading_line(&self, colors: ThemeColors, cx: &mut Context<Self>) -> gpui::Div {
        let today_button = Button::new("week-today", "Today")
            .plain()
            .on_click(cx.listener(|this, _, window, cx| this.go_today(window, cx)));
        let previous_button = Button::new("week-previous-week", "")
            .plain()
            .icon_only(icons::CHEVRON_LEFT)
            .on_click(cx.listener(|this, _, window, cx| this.turn_week(-1, window, cx)));
        let next_button = Button::new("week-next-week", "")
            .plain()
            .icon_only(icons::CHEVRON_RIGHT)
            .on_click(cx.listener(|this, _, window, cx| this.turn_week(1, window, cx)));
        div()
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
                    .child(week_words(self.monday)),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(8.0))
                    .when_some(self.heading_switch.clone(), |this, switch| {
                        this.child(switch)
                    })
                    .child(today_button)
                    .child(previous_button)
                    .child(next_button),
            )
    }
}

impl Focusable for WeekView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl EventEmitter<WeekEvent> for WeekView {}

impl Render for WeekView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;
        let heading = self.heading_line(colors, cx);
        let heads = self.day_heads(colors);
        let all_day = self.all_day_line(colors);
        let hours = self.hours_view(colors);
        div()
            .id("week-view")
            .track_focus(&self.focus_handle)
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .child(heading)
            .child(heads)
            .child(all_day)
            .child(hours)
    }
}
