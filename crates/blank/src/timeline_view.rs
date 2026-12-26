//! A list's jobs over time: one row each, a bar from its first day to its last.

use blank_core::{Json, SheetRef};
use blank_theme::ActiveTheme;
use blank_ui::{Button, PickChoice, Segmented, SegmentedEvent, TextStyles, icons};
use gpui::{Context, Entity, Render, Subscription, Window, div, prelude::*, px};

use crate::days::{MONTH_NAMES, day_from_days, days_from_civil, parse_day};

/// One job of a timeline: its row, its days and the bars that come before it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimelineBar {
    pub row: Option<Json>,       // the row's key; None: this bar cannot be dragged
    pub id: Option<String>,      // what other bars' `after` refer to
    pub name: String,            // the name shown in the name column
    pub detail: String,          // the detail shown after the name, in soft text
    pub start: Option<String>,   // "YYYY-MM-DD"; None: the row has no bar
    pub end: Option<String>,     // "YYYY-MM-DD"; None or before the start: one day
    pub after: Vec<String>,      // ids of the bars this one comes after
    pub opens: Option<SheetRef>, // what a click opens
}

/// What a person did on a timeline.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TimelineEvent {
    Opened(SheetRef), // a bar or a name that opens something was clicked
    Moved {
        row: Json,     // the key of the row behind the bar
        start: String, // the bar's new first day, written YYYY-MM-DD
        end: String,   // the bar's new last day, written YYYY-MM-DD
    },
}

/// How wide each day is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scale {
    Days,
    Weeks,
    Months,
}

impl Scale {
    /// How wide one day is drawn.
    fn day_width(self) -> f32 {
        match self {
            Scale::Days => 32.0,
            Scale::Weeks => 12.0,
            Scale::Months => 4.0,
        }
    }
}

/// The part is narrower than this: the name column takes less room.
const NARROW_BELOW: f32 = 1000.0;
/// The name column's width when it has room, and when it is narrow.
const NAME_WIDTH: f32 = 240.0;
const NAME_WIDTH_NARROW: f32 = 180.0;
/// The height of the heading line.
const HEADING_HEIGHT: f32 = 32.0;

/// The short name of a month, such as `Jan`.
fn short_month(month: u8) -> &'static str {
    &MONTH_NAMES[usize::from(month - 1)][..3]
}

/// A timeline block drawn as rows of bars under a heading of days.
pub struct TimelineView {
    /// Today's day as days from 1 January 1970.
    today: Option<i64>,
    /// The days' width.
    scale: Scale,
    /// The day at the left edge of the days, as a fractional day number.
    left_day: f64,
    /// Whether the left edge was put in its opening place.
    initialized: bool,
    /// The `Days`, `Weeks`, `Months` switch.
    segmented: Entity<Segmented>,
    /// Keeps the switch's picked events connected.
    _segmented_events: Subscription,
}

impl TimelineView {
    /// Makes a timeline for `today`, written `YYYY-MM-DD`, with `name_heading` over the
    /// names. It opens on `Weeks`.
    pub fn new(today: &str, _name_heading: &str, cx: &mut Context<Self>) -> Self {
        let segmented = cx.new(|cx| {
            Segmented::new(cx)
                .with_choices(vec![
                    PickChoice::new("days", "Days"),
                    PickChoice::new("weeks", "Weeks"),
                    PickChoice::new("months", "Months"),
                ])
                .with_chosen("weeks")
        });
        let events = cx.subscribe(
            &segmented,
            |this: &mut Self, _, event: &SegmentedEvent, cx| {
                let SegmentedEvent::Picked(key) = event;
                this.pick_scale(key.as_ref(), cx);
            },
        );
        Self {
            today: parse_day(today).map(days_from_civil),
            scale: Scale::Weeks,
            left_day: 0.0,
            initialized: false,
            segmented,
            _segmented_events: events,
        }
    }

    /// Changes the scale from the switch, keeping the day at the left edge.
    fn pick_scale(&mut self, key: &str, cx: &mut Context<Self>) {
        let scale = match key {
            "days" => Scale::Days,
            "weeks" => Scale::Weeks,
            "months" => Scale::Months,
            _ => return,
        };
        if self.scale != scale {
            self.scale = scale;
            cx.notify();
        }
    }

    /// How wide the days are in `window`, before the part has been measured.
    fn days_width(&self, window: &Window) -> f32 {
        let width = f32::from(window.viewport_size().width);
        let name = if width < NARROW_BELOW {
            NAME_WIDTH_NARROW
        } else {
            NAME_WIDTH
        };
        (width - name).max(1.0)
    }

    /// Puts the left edge in its opening place, today one fifth from the left.
    fn open(&mut self, window: &Window) {
        if self.initialized {
            return;
        }
        let shown = f64::from(self.days_width(window)) / f64::from(self.scale.day_width());
        self.left_day = self.today.map_or(0.0, |today| today as f64 - 0.2 * shown);
        self.initialized = true;
    }

    /// The days shown, in words: `December 2026` in one month, else `Dec 2026 to Feb 2027`.
    fn shown_title(&self, window: &Window) -> String {
        let shown = f64::from(self.days_width(window)) / f64::from(self.scale.day_width());
        let first = day_from_days(self.left_day.floor() as i64);
        let last = day_from_days((self.left_day + shown - 1e-4).floor() as i64);
        if (first.year, first.month) == (last.year, last.month) {
            format!(
                "{} {}",
                MONTH_NAMES[usize::from(first.month - 1)],
                first.year
            )
        } else {
            format!(
                "{} {} to {} {}",
                short_month(first.month),
                first.year,
                short_month(last.month),
                last.year
            )
        }
    }

    /// Turns the view by `direction` times three quarters of what is shown.
    fn turn(&mut self, direction: f64, window: &Window, cx: &mut Context<Self>) {
        let shown = f64::from(self.days_width(window)) / f64::from(self.scale.day_width());
        self.left_day += direction * 0.75 * shown;
        cx.notify();
    }

    /// Puts today one fifth from the left.
    fn go_today(&mut self, window: &Window, cx: &mut Context<Self>) {
        if let Some(today) = self.today {
            let shown = f64::from(self.days_width(window)) / f64::from(self.scale.day_width());
            self.left_day = today as f64 - 0.2 * shown;
            cx.notify();
        }
    }
}

impl Render for TimelineView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.open(window);
        let colors = cx.theme().colors;
        let today_button = Button::new("timeline-today", "Today")
            .plain()
            .on_click(cx.listener(|this, _, window, cx| this.go_today(window, cx)));
        let previous = Button::new("timeline-previous", "")
            .plain()
            .icon_only(icons::CHEVRON_LEFT)
            .on_click(cx.listener(|this, _, window, cx| this.turn(-1.0, window, cx)));
        let next = Button::new("timeline-next", "")
            .plain()
            .icon_only(icons::CHEVRON_RIGHT)
            .on_click(cx.listener(|this, _, window, cx| this.turn(1.0, window, cx)));
        div()
            .id(("timeline-view", cx.entity_id()))
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .child(
                div()
                    .flex_none()
                    .h(px(HEADING_HEIGHT))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_strong()
                            .text_color(colors.ink)
                            .child(self.shown_title(window)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .gap(px(8.0))
                            .child(self.segmented.clone())
                            .child(today_button)
                            .child(previous)
                            .child(next),
                    ),
            )
    }
}
