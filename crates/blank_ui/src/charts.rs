use blank_theme::ThemeColors;
use gpui::{
    App, Bounds, Font, FontStyle, FontWeight, Hsla, Pixels, ShapedLine, SharedString, TextAlign,
    TextRun, Window, fill, point, px, size,
};

use crate::{UI_FONT, ui_font_features};

/// The painted text styles shared by the charts.
#[derive(Clone, Copy)]
pub(crate) struct ChartText {
    /// The font size in pixels.
    pub size: f32,
    /// The line height in pixels.
    pub line_height: f32,
    /// The font weight.
    pub weight: FontWeight,
}

/// Meta text: 12/16 regular.
pub(crate) const META: ChartText = ChartText {
    size: 12.0,
    line_height: 16.0,
    weight: FontWeight::NORMAL,
};

/// Body text: 14/20 regular.
pub(crate) const BODY: ChartText = ChartText {
    size: 14.0,
    line_height: 20.0,
    weight: FontWeight::NORMAL,
};

/// Strong text: 14/20 medium.
pub(crate) const STRONG: ChartText = ChartText {
    size: 14.0,
    line_height: 20.0,
    weight: FontWeight::MEDIUM,
};

/// Title text: 21/28 semibold.
pub(crate) const TITLE: ChartText = ChartText {
    size: 21.0,
    line_height: 28.0,
    weight: FontWeight::SEMIBOLD,
};

/// The bounds, colours and format shared while drawing one chart.
pub(crate) struct DrawContext<'a> {
    /// The room the whole chart is given.
    pub bounds: Bounds<Pixels>,
    /// The active theme's colours.
    pub colors: &'a ThemeColors,
    /// How the caller wants figures written.
    pub format: &'a FigureFormat,
}

/// The area a chart draws its plot in.
#[derive(Clone, Copy)]
pub(crate) struct PlotArea {
    /// The left edge of the grid lines, after the axis.
    pub left: Pixels,
    /// The right edge of the grid lines.
    pub right: Pixels,
    /// The top grid line.
    pub top: Pixels,
    /// The bottom grid line.
    pub bottom: Pixels,
}

impl PlotArea {
    /// The y position of `value` within the plot area.
    pub(crate) fn y_for(&self, value: f64, scale: &Scale) -> Pixels {
        let span = (scale.max - scale.min).max(f64::EPSILON);
        let fraction = ((value - scale.min) / span).clamp(0.0, 1.0) as f32;
        self.bottom - (self.bottom - self.top) * fraction
    }
}

/// The left axis of a chart: its width and the figure of each grid line.
pub(crate) struct Axis {
    /// The width of the axis, the widest figure plus 8.
    pub width: Pixels,
    /// The figure of each grid line, in order.
    pub labels: Vec<String>,
}

/// How the caller wants figures written: words before and after, and decimal places.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FigureFormat {
    prefix: Option<SharedString>,
    suffix: Option<SharedString>,
    decimals: u8,
}

impl FigureFormat {
    /// Creates a format for whole numbers with no words before or after.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the words placed before each figure.
    pub fn prefix(mut self, prefix: impl Into<SharedString>) -> Self {
        self.prefix = Some(prefix.into());
        self
    }

    /// Sets the words placed after each figure.
    pub fn suffix(mut self, suffix: impl Into<SharedString>) -> Self {
        self.suffix = Some(suffix.into());
        self
    }

    /// Sets how many decimal places to show, from 0 to 2.
    pub fn decimals(mut self, decimals: u8) -> Self {
        self.decimals = decimals;
        self
    }

    /// The number of decimal places to show, kept between 0 and 2.
    pub(crate) fn decimal_places(&self) -> u8 {
        self.decimals.min(2)
    }
}

/// One series of a chart: its name, its values and optional ready-made figure texts.
#[derive(Clone, Default)]
pub struct ChartSeries {
    pub(crate) name: SharedString,
    pub(crate) values: Vec<f64>,
    pub(crate) shown: Option<Vec<Option<SharedString>>>,
}

impl ChartSeries {
    /// Creates a series with a name and its values. Non-finite values count as missing.
    pub fn new(name: impl Into<SharedString>, values: Vec<f64>) -> Self {
        Self {
            name: name.into(),
            values,
            shown: None,
        }
    }

    /// Gives a ready-to-read text for each value, lined up with the values.
    pub fn shown(mut self, shown: Vec<Option<SharedString>>) -> Self {
        self.shown = Some(shown);
        self
    }

    /// Gives a ready-to-read text for every value, lined up with the values.
    pub fn shown_texts(mut self, shown: Vec<impl Into<SharedString>>) -> Self {
        self.shown = Some(shown.into_iter().map(|text| Some(text.into())).collect());
        self
    }
}

/// Writes a figure with digit grouping, words before and after, and up to four `decimals`.
pub(crate) fn format_figure_with(value: f64, format: &FigureFormat, decimals: u8) -> String {
    if !value.is_finite() {
        return String::new();
    }
    let decimals = decimals.min(4) as usize;
    let abs_text = format!("{:.*}", decimals, value.abs());
    let nonzero = abs_text.chars().any(|ch| ch.is_ascii_digit() && ch != '0');
    let mut out = String::new();
    if value < 0.0 && nonzero {
        out.push('-');
    }
    if let Some(prefix) = &format.prefix {
        out.push_str(prefix);
    }
    out.push_str(&group_digits(&abs_text));
    if let Some(suffix) = &format.suffix {
        out.push_str(suffix);
    }
    out
}

/// Adds a comma between each group of three digits in the whole part of a number.
fn group_digits(text: &str) -> String {
    let (whole, fraction) = match text.find('.') {
        Some(index) => (&text[..index], &text[index..]),
        None => (text, ""),
    };
    let mut out = String::with_capacity(text.len() + whole.len() / 3);
    for (index, ch) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.push_str(fraction);
    out
}

/// The round scale lines a chart draws, at most five.
#[derive(Clone, Debug)]
pub(crate) struct Scale {
    /// The lowest line.
    pub min: f64,
    /// The highest line.
    pub max: f64,
    /// The round values of the lines in order.
    pub lines: Vec<f64>,
    /// The decimal places needed to tell the lines apart, up to four.
    pub step_decimals: u8,
}

/// Snaps an index near a whole number down to that whole number.
fn snap_floor(x: f64) -> Option<i64> {
    if !x.is_finite() || x.abs() > 1e12 {
        return None;
    }
    let rounded = x.round();
    let value = if (x - rounded).abs() <= 1e-9 * x.abs().max(1.0) {
        rounded
    } else {
        x.floor()
    };
    Some(value as i64)
}

/// Snaps an index near a whole number up to that whole number.
fn snap_ceil(x: f64) -> Option<i64> {
    if !x.is_finite() || x.abs() > 1e12 {
        return None;
    }
    let rounded = x.round();
    let value = if (x - rounded).abs() <= 1e-9 * x.abs().max(1.0) {
        rounded
    } else {
        x.ceil()
    };
    Some(value as i64)
}

/// How many decimal places a round step needs, between 0 and 4.
fn decimals_for_step(step: f64) -> u8 {
    if !step.is_finite() || step <= 0.0 {
        return 0;
    }
    for decimals in 0..=4u8 {
        let scaled = step * 10f64.powi(i32::from(decimals));
        if (scaled - scaled.round()).abs() < 1e-6 {
            return decimals;
        }
    }
    4
}

/// Chooses at most five round scale lines, of 1, 2 or 5 times a power of ten, that cover
/// the values between `min_value` and `max_value`.
pub(crate) fn build_scale(min_value: f64, max_value: f64, include_zero: bool) -> Scale {
    let mut lo = if include_zero {
        min_value.min(0.0)
    } else {
        min_value
    };
    let mut hi = if include_zero {
        max_value.max(0.0)
    } else {
        max_value
    };
    if !lo.is_finite() || !hi.is_finite() {
        lo = 0.0;
        hi = 0.0;
    }
    if !include_zero && lo == hi {
        lo = lo.min(0.0);
        hi = hi.max(0.0);
    }
    if lo == hi {
        return Scale {
            min: 0.0,
            max: 1.0,
            lines: vec![0.0, 1.0],
            step_decimals: 0,
        };
    }
    if lo > hi {
        std::mem::swap(&mut lo, &mut hi);
    }
    let span = hi - lo;
    let exponent = span.log10().floor() as i32;
    let mut chosen: Option<(f64, i64, i64)> = None;
    'steps: for power in (exponent - 2)..=(exponent + 6) {
        for mantissa in [1.0, 2.0, 5.0] {
            let step = mantissa * 10f64.powi(power);
            if !step.is_finite() || step <= 0.0 {
                continue;
            }
            let Some(low_index) = snap_floor(lo / step) else {
                continue;
            };
            let Some(high_index) = snap_ceil(hi / step) else {
                continue;
            };
            if high_index >= low_index && high_index - low_index <= 4 {
                chosen = Some((step, low_index, high_index));
                break 'steps;
            }
        }
    }
    let (step, low_index, high_index) = chosen.unwrap_or_else(|| (span / 4.0, 0, 4));
    let lines: Vec<f64> = (low_index..=high_index)
        .map(|index| {
            let value = index as f64 * step;
            if value == 0.0 { 0.0 } else { value }
        })
        .collect();
    let min = lines.first().copied().unwrap_or(0.0);
    let max = lines.last().copied().unwrap_or(1.0);
    Scale {
        min,
        max,
        lines,
        step_decimals: decimals_for_step(step),
    }
}

/// The series colour for `index`, cycling through the six chart tokens.
pub(crate) fn series_color(colors: &ThemeColors, index: usize) -> Hsla {
    match index % 6 {
        0 => colors.chart_1,
        1 => colors.chart_2,
        2 => colors.chart_3,
        3 => colors.chart_4,
        4 => colors.chart_5,
        _ => colors.chart_6,
    }
}

/// Shapes one line of chart text with equal-width figures.
pub(crate) fn shape_line(window: &Window, text: &str, style: ChartText, color: Hsla) -> ShapedLine {
    let clean: SharedString = if text.contains(['\n', '\r']) {
        text.replace(['\r', '\n'], " ").into()
    } else {
        text.to_owned().into()
    };
    let runs = [TextRun {
        len: clean.len(),
        font: Font {
            family: UI_FONT.into(),
            features: ui_font_features(),
            fallbacks: None,
            weight: style.weight,
            style: FontStyle::Normal,
        },
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    }];
    window
        .text_system()
        .shape_line(clean, px(style.size), &runs, None)
}

/// The width of one line of chart text.
pub(crate) fn text_width(window: &Window, text: &str, style: ChartText, color: Hsla) -> Pixels {
    shape_line(window, text, style, color).width()
}

/// Cuts a line of text with an ellipsis when it is wider than `max_width`.
pub(crate) fn ellipsize(
    window: &Window,
    text: &str,
    max_width: Pixels,
    style: ChartText,
    color: Hsla,
) -> SharedString {
    if text.is_empty() || text_width(window, text, style, color) <= max_width {
        return text.to_owned().into();
    }
    if max_width <= px(0.0) {
        return "".into();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut low = 0usize;
    let mut high = chars.len();
    while low < high {
        let mid = (low + high).div_ceil(2);
        let mut candidate: String = chars[..mid].iter().collect();
        candidate.push('…');
        if text_width(window, &candidate, style, color) <= max_width {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    if low == 0 {
        if text_width(window, "…", style, color) <= max_width {
            return "…".into();
        }
        return "".into();
    }
    let mut out: String = chars[..low].iter().collect();
    out.push('…');
    out.into()
}

/// Draws the title at the top of a chart and returns its bottom edge.
pub(crate) fn draw_title(
    window: &mut Window,
    cx: &mut App,
    bounds: Bounds<Pixels>,
    title: &str,
    colors: &ThemeColors,
) -> Pixels {
    let line = shape_line(
        window,
        &ellipsize(window, title, bounds.size.width, STRONG, colors.ink),
        STRONG,
        colors.ink,
    );
    let _ = line.paint(
        bounds.origin,
        px(STRONG.line_height),
        TextAlign::Left,
        None,
        window,
        cx,
    );
    bounds.top() + px(STRONG.line_height)
}

/// Where the next legend entry stands after the ones before it.
#[derive(Clone, Copy)]
struct LegendCursor {
    /// The next left edge to use.
    x: Pixels,
    /// The line the next entry will stand on, from zero.
    line: usize,
    /// Whether the line already holds an entry.
    row_has_entry: bool,
}

impl LegendCursor {
    /// Places one entry of `width`, wrapping to the next line when it does not fit.
    /// Returns the left edge, the line and the cursor after it, or `None` when a third
    /// line would be needed.
    fn place(self, bounds: Bounds<Pixels>, width: Pixels) -> Option<(Pixels, usize, Self)> {
        let wraps = self.row_has_entry && self.x + width > bounds.right() + px(0.5);
        let line = if wraps { self.line + 1 } else { self.line };
        if line >= 2 {
            return None;
        }
        let left = if wraps { bounds.left() } else { self.x };
        let next = Self {
            x: left + width + px(16.0),
            line,
            row_has_entry: true,
        };
        Some((left, line, next))
    }
}

/// One series named in a chart's legend, placed on a line.
struct LegendEntry {
    /// The series index, which gives its colour.
    index: usize,
    /// The words shown, already cut to fit.
    name: SharedString,
    /// The left edge of the square.
    left: Pixels,
    /// The line, from zero.
    line: usize,
}

/// The last legend entry, standing in for the series that did not fit.
struct LegendOverflow {
    /// The words shown, such as `and 12 more`.
    text: SharedString,
    /// The left edge of the words.
    left: Pixels,
    /// The line, from zero.
    line: usize,
}

/// Draws the series legend under the title and returns its bottom edge.
/// The legend takes at most two lines; what does not fit is cut and the last entry
/// shown reads `and N more`.
pub(crate) fn draw_legend(
    window: &mut Window,
    cx: &mut App,
    bounds: Bounds<Pixels>,
    top: Pixels,
    series: &[ChartSeries],
    colors: &ThemeColors,
) -> Pixels {
    if series.is_empty() {
        return top;
    }
    let max_name_width = (bounds.size.width - px(14.0)).max(px(0.0));
    let mut cursor = LegendCursor {
        x: bounds.left(),
        line: 0,
        row_has_entry: false,
    };
    let mut cursors = vec![cursor];
    let mut entries = Vec::new();
    for (index, item) in series.iter().enumerate() {
        let name = ellipsize(window, &item.name, max_name_width, META, colors.ink_2);
        let width = px(14.0) + text_width(window, &name, META, colors.ink_2);
        let Some((left, line, next)) = cursor.place(bounds, width) else {
            break;
        };
        entries.push(LegendEntry {
            index,
            name,
            left,
            line,
        });
        cursor = next;
        cursors.push(cursor);
    }
    let mut overflow = None;
    if entries.len() < series.len() {
        for shown in (0..=entries.len()).rev() {
            let remaining = series.len() - shown;
            let raw = format!("and {remaining} more");
            let text = ellipsize(
                window,
                &raw,
                bounds.size.width.max(px(0.0)),
                META,
                colors.ink_3,
            );
            let width = text_width(window, &text, META, colors.ink_3);
            if let Some((left, line, _next)) = cursors[shown].place(bounds, width) {
                overflow = Some(LegendOverflow { text, left, line });
                entries.truncate(shown);
                break;
            }
        }
    }
    let mut last_line = 0usize;
    for entry in &entries {
        let y = top + px(entry.line as f32 * META.line_height);
        window.paint_quad(
            fill(
                Bounds::new(point(entry.left, y + px(4.0)), size(px(8.0), px(8.0))),
                series_color(colors, entry.index),
            )
            .corner_radii(px(2.0)),
        );
        let line = shape_line(window, &entry.name, META, colors.ink_2);
        let _ = line.paint(
            point(entry.left + px(14.0), y),
            px(META.line_height),
            TextAlign::Left,
            None,
            window,
            cx,
        );
        last_line = last_line.max(entry.line);
    }
    if let Some(overflow) = &overflow {
        let y = top + px(overflow.line as f32 * META.line_height);
        let line = shape_line(window, &overflow.text, META, colors.ink_3);
        let _ = line.paint(
            point(overflow.left, y),
            px(META.line_height),
            TextAlign::Left,
            None,
            window,
            cx,
        );
        last_line = last_line.max(overflow.line);
    }
    let lines = last_line + 1;
    top + px(lines as f32 * META.line_height)
}

/// Draws the no-data title and centred message.
pub(crate) fn draw_no_data(
    window: &mut Window,
    cx: &mut App,
    bounds: Bounds<Pixels>,
    title: &str,
    colors: &ThemeColors,
) {
    let title_bottom = draw_title(window, cx, bounds, title, colors);
    let room_top = title_bottom + px(12.0);
    let room_height = (bounds.bottom() - room_top).max(px(0.0));
    let line = shape_line(window, "No data yet.", BODY, colors.ink_3);
    let x = bounds.left() + ((bounds.size.width - line.width()).max(px(0.0))) * 0.5;
    let y = (room_top + (room_height - px(BODY.line_height)) * 0.5).max(bounds.top());
    let _ = line.paint(
        point(x, y),
        px(BODY.line_height),
        TextAlign::Left,
        None,
        window,
        cx,
    );
}

/// The left axis width and the figure of each grid line.
pub(crate) fn axis_labels(
    scale: &Scale,
    format: &FigureFormat,
    window: &Window,
    colors: &ThemeColors,
) -> Axis {
    let decimals = format.decimal_places().max(scale.step_decimals);
    let labels: Vec<String> = scale
        .lines
        .iter()
        .map(|value| format_figure_with(*value, format, decimals))
        .collect();
    let widest = labels
        .iter()
        .map(|label| text_width(window, label, META, colors.ink_3))
        .fold(px(0.0), |widest, width| widest.max(width));
    Axis {
        width: widest + px(8.0),
        labels,
    }
}

/// Draws the grid lines and the scale figures at the left axis.
pub(crate) fn draw_grid(
    window: &mut Window,
    cx: &mut App,
    ctx: &DrawContext<'_>,
    plot: PlotArea,
    axis: &Axis,
    scale: &Scale,
) {
    for (value, label) in scale.lines.iter().zip(axis.labels.iter()) {
        let y = plot.y_for(*value, scale);
        let color = if *value == 0.0 {
            ctx.colors.hairline_strong
        } else {
            ctx.colors.hairline
        };
        window.paint_quad(fill(
            Bounds::new(
                point(plot.left, y),
                size((plot.right - plot.left).max(px(0.0)), px(1.0)),
            ),
            color,
        ));
        let line = shape_line(window, label, META, ctx.colors.ink_3);
        let _ = line.paint(
            point(ctx.bounds.left(), y - px(8.0)),
            px(META.line_height),
            TextAlign::Right,
            Some((axis.width - px(8.0)).max(px(0.0))),
            window,
            cx,
        );
    }
}

/// The range of the last labels that fit in `available_width`, each needing `slot_width`.
/// The newest labels stand at the end, so the earliest ones are left out.
pub(crate) fn fitting_labels(
    count: usize,
    available_width: f32,
    slot_width: f32,
) -> std::ops::Range<usize> {
    if count == 0 {
        return 0..0;
    }
    if !available_width.is_finite()
        || !slot_width.is_finite()
        || available_width <= 0.0
        || slot_width <= 0.0
    {
        return count..count;
    }
    let slots = (available_width / slot_width).floor();
    let keep = if slots >= count as f32 {
        count
    } else if slots <= 0.0 {
        0
    } else {
        slots as usize
    };
    count - keep..count
}

/// Draws the labels under the drawing, thinning them evenly so none overlap.
pub(crate) fn draw_x_labels(
    window: &mut Window,
    cx: &mut App,
    labels: &[SharedString],
    centers: &[Pixels],
    plot: PlotArea,
    y: Pixels,
    colors: &ThemeColors,
) {
    let count = labels.len().min(centers.len());
    if count == 0 {
        return;
    }
    let plot_width = (plot.right - plot.left).max(px(0.0));
    let max_label = px(96.0).min(plot_width);
    if max_label <= px(0.0) {
        return;
    }
    let texts: Vec<SharedString> = labels[..count]
        .iter()
        .map(|label| ellipsize(window, label, max_label, META, colors.ink_3))
        .collect();
    let widths: Vec<Pixels> = texts
        .iter()
        .map(|text| text_width(window, text, META, colors.ink_3))
        .collect();
    let mut stride = 1usize;
    while stride < count {
        let mut fits = true;
        let mut index = 0usize;
        while index + stride < count {
            let next = index + stride;
            let distance = if centers[next] >= centers[index] {
                centers[next] - centers[index]
            } else {
                centers[index] - centers[next]
            };
            if distance < (widths[index] + widths[next]) * 0.5 + px(8.0) {
                fits = false;
                break;
            }
            index += stride;
        }
        if fits {
            break;
        }
        stride += 1;
    }
    for index in (0..count).step_by(stride) {
        let width = widths[index];
        let min_center = plot.left + width * 0.5;
        let max_center = (plot.right - width * 0.5).max(min_center);
        let center = centers[index].max(min_center).min(max_center);
        let left = center - width * 0.5;
        let line = shape_line(window, &texts[index], META, colors.ink_3);
        let _ = line.paint(
            point(left, y),
            px(META.line_height),
            TextAlign::Left,
            None,
            window,
            cx,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Figures group digits, show the asked decimals and keep the sign before the words.
    #[test]
    fn writes_figures() {
        let write = |value: f64, format: &FigureFormat| {
            format_figure_with(value, format, format.decimal_places())
        };
        let plain = FigureFormat::new();
        assert_eq!(write(12400.0, &plain), "12,400");
        assert_eq!(write(0.0, &plain), "0");
        assert_eq!(write(-1350.0, &plain), "-1,350");
        assert_eq!(write(1234567.891, &plain), "1,234,568");

        let money = FigureFormat::new().prefix("£").decimals(2);
        assert_eq!(write(4200.5, &money), "£4,200.50");
        assert_eq!(write(-1350.0, &money), "-£1,350.00");

        let percent = FigureFormat::new().suffix("%").decimals(1);
        assert_eq!(write(15.26, &percent), "15.3%");
        assert_eq!(
            write(15.0, &FigureFormat::new().suffix("%").decimals(5)),
            "15.00%"
        );
        assert_eq!(write(6.5, &FigureFormat::new().decimals(1)), "6.5");
    }

    /// When labels outnumber the room, the last ones that fit are kept.
    #[test]
    fn fitting_labels_keeps_the_last_ones_that_fit() {
        assert_eq!(fitting_labels(0, 212.0, 1.0), 0..0);
        assert_eq!(fitting_labels(60, 212.0, 1.0), 0..60);
        assert_eq!(fitting_labels(300, 212.0, 1.0), 88..300);
        assert_eq!(fitting_labels(300, 212.0, 2.0), 194..300);
        assert_eq!(fitting_labels(10, 5.5, 1.0), 5..10);
        assert_eq!(fitting_labels(10, 0.5, 1.0), 10..10);
        assert_eq!(fitting_labels(10, f32::NAN, 1.0), 10..10);
    }

    /// Small steps use enough decimals to tell the scale's lines apart, up to four.
    #[test]
    fn small_scale_steps_use_enough_decimals() {
        let format = FigureFormat::new();
        let small = build_scale(0.0, 0.004, true);
        assert_eq!(small.step_decimals, 3);
        let labels: Vec<String> = small
            .lines
            .iter()
            .map(|value| format_figure_with(*value, &format, small.step_decimals))
            .collect();
        let unique: std::collections::BTreeSet<&String> = labels.iter().collect();
        assert_eq!(unique.len(), labels.len());

        let tiny = build_scale(0.0, 0.0004, true);
        assert_eq!(tiny.step_decimals, 4);
        assert_eq!(format_figure_with(0.0001, &format, 4), "0.0001");
        assert_eq!(format_figure_with(-0.0002, &format, 4), "-0.0002");
        assert_eq!(build_scale(0.0, 0.000004, true).step_decimals, 4);
    }

    /// Scale lines are round values, cover the range and never number more than five.
    #[test]
    fn scale_lines_are_round_and_at_most_five() {
        let values = |min, max, include_zero| build_scale(min, max, include_zero).lines;
        assert_eq!(values(0.0, 0.0, true), vec![0.0, 1.0]);
        assert_eq!(values(0.0, 4.0, true), vec![0.0, 1.0, 2.0, 3.0, 4.0]);
        assert_eq!(
            values(-1350.0, 4200.0, true),
            vec![-2000.0, 0.0, 2000.0, 4000.0, 6000.0]
        );
        assert_eq!(
            values(6900.0, 12400.0, false),
            vec![6000.0, 8000.0, 10000.0, 12000.0, 14000.0]
        );
        assert_eq!(values(7.0, 7.0, false), vec![0.0, 2.0, 4.0, 6.0, 8.0]);
        assert_eq!(values(0.0, 22.0, true), vec![0.0, 10.0, 20.0, 30.0]);
        for (min, max, zero) in [
            (0.0, 0.0, true),
            (0.0, 4.0, true),
            (-1350.0, 4200.0, true),
            (6900.0, 12400.0, false),
            (7.0, 7.0, false),
            (0.0, 1240000.0, true),
        ] {
            let lines = values(min, max, zero);
            assert!(!lines.is_empty() && lines.len() <= 5);
        }
    }
}
