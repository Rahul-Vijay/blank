//! A list's jobs over time: one row each, a bar from its first day to its last.

use blank_theme::ActiveTheme;
use blank_ui::TextStyles;
use gpui::{Context, Render, Window, div, prelude::*, px};

use crate::days::{MONTH_NAMES, day_from_days, days_from_civil, parse_day};

/// The part is narrower than this: the name column takes less room.
const NARROW_BELOW: f32 = 1000.0;
/// The name column's width when it has room, and when it is narrow.
const NAME_WIDTH: f32 = 240.0;
const NAME_WIDTH_NARROW: f32 = 180.0;
/// The height of the heading line.
const HEADING_HEIGHT: f32 = 32.0;
/// How wide one day is on `Weeks`, where the timeline opens.
const WEEKS_DAY_WIDTH: f32 = 12.0;

/// The short name of a month, such as `Jan`.
fn short_month(month: u8) -> &'static str {
    &MONTH_NAMES[usize::from(month - 1)][..3]
}

/// A timeline block drawn as rows of bars under a heading of days.
pub struct TimelineView {
    /// Today's day as days from 1 January 1970.
    today: Option<i64>,
    /// The day at the left edge of the days, as a fractional day number.
    left_day: f64,
    /// Whether the left edge was put in its opening place.
    initialized: bool,
}

impl TimelineView {
    /// Makes a timeline for `today`, written `YYYY-MM-DD`, with `name_heading` over the
    /// names. It opens on `Weeks`.
    pub fn new(today: &str, _name_heading: &str, _cx: &mut Context<Self>) -> Self {
        Self {
            today: parse_day(today).map(days_from_civil),
            left_day: 0.0,
            initialized: false,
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
        let shown = f64::from(self.days_width(window)) / f64::from(WEEKS_DAY_WIDTH);
        self.left_day = self.today.map_or(0.0, |today| today as f64 - 0.2 * shown);
        self.initialized = true;
    }

    /// The days shown, in words: `December 2026` in one month, else `Dec 2026 to Feb 2027`.
    fn shown_title(&self, window: &Window) -> String {
        let shown = f64::from(self.days_width(window)) / f64::from(WEEKS_DAY_WIDTH);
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
}

impl Render for TimelineView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.open(window);
        let colors = cx.theme().colors;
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
                    .min_w_0()
                    .truncate()
                    .text_strong()
                    .text_color(colors.ink)
                    .child(self.shown_title(window)),
            )
    }
}
