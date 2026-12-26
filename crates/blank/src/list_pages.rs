//! A list shown one page of rows at a time: which page holds a row, which page numbers
//! stand under the table and how many rows the page shows.

use blank_core::{ListLook, ListPage};
use blank_theme::ActiveTheme;
use blank_ui::{
    Button, PickChoice, PickList, PickListEvent, TextStyles, ToastTone, TooltipExt, icons, sizes,
};
use gpui::{AnyElement, Context, Entity, Subscription, Window, div, prelude::*, px};

use crate::list_choices::grouped;

use super::{ListNotice, ListView, ROW_EDGE};

/// The room between the parts along the page line.
const PAGE_LINE_GAP: f32 = 12.0;
/// The room between the back arrow, the page numbers and the on arrow.
const PAGE_GAP: f32 = 6.0;
/// How wide the gap in the page numbers is.
const PAGE_DOTS_WIDTH: f32 = 18.0;
/// How wide a page number is at least.
const PAGE_NUMBER_MIN: f32 = 26.0;
/// How wide the pick for how many rows a page holds is.
const PAGE_SIZE_WIDTH: f32 = 124.0;
/// How wide the room for one digit of a page number is.
const PAGE_DIGIT_WIDTH: f32 = 7.0;
/// The least width one letter of the words takes.
const PAGE_WORD_CHAR_WIDTH: f32 = 6.5;

/// How wide a page number's words are at least.
fn page_number_width(number: usize) -> f32 {
    let digits = number.to_string().chars().count() as f32;
    (digits * PAGE_DIGIT_WIDTH + 16.0).max(PAGE_NUMBER_MIN)
}

/// How wide the page numbers and their gaps are.
fn page_marks_width(marks: &[PageMark]) -> f32 {
    let marks_count = marks.len() as f32;
    let width: f32 = marks
        .iter()
        .map(|mark| match mark {
            PageMark::Number(number) => page_number_width(*number),
            PageMark::Gap => PAGE_DOTS_WIDTH,
        })
        .sum();
    width + PAGE_GAP * (marks_count - 1.0).max(0.0)
}

/// How wide the words where the person is are.
fn page_words_width(words: &str) -> f32 {
    words.chars().count() as f32 * PAGE_WORD_CHAR_WIDTH
}

/// The width of the two arrows, and the gap between them when the numbers are left out.
fn page_arrows_width() -> f32 {
    2.0 * sizes::CONTROL_HEIGHT + PAGE_GAP
}

/// Where a list is in its pages: the page asked for, the page shown, and the page size
/// the window last learned from the list.
pub(super) struct Pages {
    page: usize,
    shown: usize,
    shown_per_page: u32,
    per_page: Option<u32>,
    /// The pick for how many rows a page holds, once it has been drawn.
    pick: Option<Entity<PickList>>,
    /// The subscription to the pick's changes.
    pick_events: Option<Subscription>,
    /// Whether the page size pick should open once the line has been drawn, for pictures.
    open_pick: bool,
    /// Counts page size choices so late answers for older choices are ignored.
    size_saves: u64,
}

impl Default for Pages {
    fn default() -> Self {
        Self {
            page: 1,
            shown: 0,
            shown_per_page: 0,
            per_page: None,
            pick: None,
            pick_events: None,
            open_pick: false,
            size_saves: 0,
        }
    }
}

impl Pages {
    fn request(&self) -> (usize, u32, bool) {
        (
            self.page.max(1),
            self.per_page.unwrap_or(ListLook::PAGE_ROWS),
            self.per_page.is_some(),
        )
    }

    fn learn(&mut self, per_page: u32) {
        self.per_page = Some(ListLook::page_rows(per_page));
    }

    fn clamp(&mut self, last: usize) {
        self.page = last.max(1);
    }

    /// Forgets the pages while another list is opened.
    pub(super) fn reset(&mut self) {
        self.page = 1;
        self.shown = 0;
        self.shown_per_page = 0;
        self.per_page = None;
        self.size_saves = self.size_saves.wrapping_add(1);
    }

    /// Starts again at the first page, as a new search, sort, filter or saved view does.
    pub(super) fn restart(&mut self) {
        self.page = 1;
    }

    /// Starts again at the first page of the same list, as another process does.
    pub(super) fn first_page(&mut self) {
        self.page = 1;
    }

    /// Notes that the page could not be read and is no longer on screen.
    pub(super) fn failed(&mut self) {
        self.shown = 0;
    }

    /// Notes that `page` is now on screen, and whether the page or its size changed.
    pub(super) fn take_upon_show(&mut self, page: &ListPage) -> bool {
        let per_page = page.look.per_page;
        let changed = self.shown == 0 || self.shown != self.page || self.shown_per_page != per_page;
        self.shown = self.page;
        self.shown_per_page = per_page;
        self.per_page = Some(per_page);
        changed
    }
}

impl ListView {
    /// The page asked for, the size it holds and whether that size is known yet.
    pub fn page_request(&self) -> (usize, u32, bool) {
        self.pages.request()
    }

    pub fn learn_page_size(&mut self, per_page: u32) {
        self.pages.learn(per_page);
    }

    /// Moves the page asked for to `last`, for when it no longer exists.
    pub fn clamp_page(&mut self, last: usize) {
        self.pages.clamp(last);
    }

    /// The words and page buttons under a list that has more rows than one page holds.
    pub(super) fn page_line(
        &mut self,
        list_width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let page = self.page.as_ref()?;
        let per_page = page.look.per_page;
        let total = page.matching.unwrap_or(page.rows.len() as u64);
        if total <= u64::from(per_page) {
            return None;
        }
        let pages = page_count(total, per_page);
        let page_no = self.pages.shown.clamp(1, pages);
        let words = page_words(page_no, per_page, total);
        let marks = page_marks(page_no, pages);
        let colors = cx.theme().colors;
        let edges = 2.0 * ROW_EDGE;
        let full_width = edges
            + page_words_width(&words)
            + PAGE_LINE_GAP
            + page_arrows_width()
            + PAGE_GAP
            + page_marks_width(&marks)
            + PAGE_LINE_GAP
            + PAGE_SIZE_WIDTH;
        let numbers_fit = list_width >= full_width;
        let words_fit = list_width
            >= edges
                + page_words_width(&words)
                + PAGE_LINE_GAP
                + page_arrows_width()
                + PAGE_LINE_GAP
                + PAGE_SIZE_WIDTH;
        let show_words = numbers_fit || words_fit;
        let chosen_size = self.pages.per_page.unwrap_or(per_page);
        let pick = self.ensure_page_pick(window, cx);
        let chosen: gpui::SharedString = chosen_size.to_string().into();
        if pick.read(cx).chosen() != Some(chosen.as_str()) {
            pick.update(cx, |pick, cx| pick.set_chosen(Some(chosen), cx));
        }
        if self.pages.open_pick {
            self.pages.open_pick = false;
            let pick = pick.clone();
            window.defer(cx, move |window, cx| {
                pick.update(cx, |pick, cx| pick.open(window, cx));
            });
        }
        let pick_box = div().flex_none().w(px(PAGE_SIZE_WIDTH)).child(pick);
        let previous = Button::new("list-page-previous", "")
            .plain()
            .icon_only(icons::CHEVRON_LEFT)
            .disabled(page_no <= 1)
            .on_click(cx.listener(|this, _, _, cx| this.turn_page(false, cx)));
        let next = Button::new("list-page-next", "")
            .plain()
            .icon_only(icons::CHEVRON_RIGHT)
            .disabled(page_no >= pages)
            .on_click(cx.listener(|this, _, _, cx| this.turn_page(true, cx)));
        let mut numbers = div().flex().items_center().gap(px(2.0)).flex_none();
        for mark in marks {
            match mark {
                PageMark::Gap => {
                    numbers = numbers.child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .w(px(PAGE_DOTS_WIDTH))
                            .h(px(26.0))
                            .text_meta()
                            .text_color(colors.soft)
                            .child("…"),
                    );
                }
                PageMark::Number(number) => {
                    let chosen = number == page_no;
                    let number_text = number.to_string();
                    let button = div()
                        .id(("list-page-number", number))
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .h(px(26.0))
                        .min_w(px(PAGE_NUMBER_MIN))
                        .px(px(8.0))
                        .rounded(px(sizes::CORNER_SMALL))
                        .text_button()
                        .text_color(if chosen { colors.ink } else { colors.soft })
                        .when(chosen, |this| this.bg(colors.pick))
                        .when(!chosen, |this| {
                            this.cursor_pointer().hover(move |style| {
                                style.bg(colors.btn_over).text_color(colors.ink)
                            })
                        })
                        .on_click(cx.listener(move |this, _, _, cx| this.go_to_page(number, cx)))
                        .child(number_text);
                    numbers = numbers.child(button);
                }
            }
        }
        let pager = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(PAGE_GAP))
            .child(
                div()
                    .id("list-page-previous-tip")
                    .flex_none()
                    .with_tooltip("Previous page")
                    .child(previous),
            )
            .when(numbers_fit, |pager| pager.child(numbers))
            .child(
                div()
                    .id("list-page-next-tip")
                    .flex_none()
                    .with_tooltip("Next page")
                    .child(next),
            );
        Some(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_end()
                .gap(px(PAGE_LINE_GAP))
                .h(px(sizes::CONTROL_HEIGHT))
                .w_full()
                .px(px(ROW_EDGE))
                .border_t_1()
                .border_color(colors.edge)
                .bg(colors.bg)
                .when(show_words, |line| {
                    line.child(
                        div()
                            .flex_none()
                            .whitespace_nowrap()
                            .text_meta()
                            .text_color(colors.soft)
                            .child(words),
                    )
                })
                .child(pager)
                .child(pick_box)
                .into_any_element(),
        )
    }

    /// Shows `page` of the open list, if it is not already the page asked for.
    pub fn go_to_page(&mut self, page: usize, cx: &mut Context<Self>) {
        let Some(list) = self.page.as_ref() else {
            return;
        };
        let total = list.matching.unwrap_or(list.rows.len() as u64);
        let last = page_count(total, list.look.per_page);
        let page = page.clamp(1, last);
        if page == self.pages.page.max(1) {
            return;
        }
        self.pages.page = page;
        cx.emit(ListNotice::PageChanged);
        cx.notify();
    }

    /// Turns one page back or on from the page on screen.
    pub fn turn_page(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Some(list) = self.page.as_ref() else {
            return;
        };
        let total = list.matching.unwrap_or(list.rows.len() as u64);
        let last = page_count(total, list.look.per_page);
        let shown = self.pages.shown.clamp(1, last);
        let page = if forward {
            (shown + 1).min(last)
        } else {
            shown.saturating_sub(1).max(1)
        };
        self.go_to_page(page, cx);
    }

    /// The words where the person is in the list's pages, once one is shown.
    pub fn page_words(&self) -> Option<String> {
        let page = self.page.as_ref()?;
        let per_page = page.look.per_page;
        let total = page.matching.unwrap_or(page.rows.len() as u64);
        Some(page_words(self.pages.shown.max(1), per_page, total))
    }

    /// The 1-based page on screen, once one is shown.
    pub fn page_number(&self) -> Option<usize> {
        self.page.as_ref()?;
        Some(self.pages.shown.max(1))
    }

    /// The last page of the list, once one is shown.
    pub fn last_page(&self) -> Option<usize> {
        let page = self.page.as_ref()?;
        let total = page.matching.unwrap_or(page.rows.len() as u64);
        Some(page_count(total, page.look.per_page))
    }

    /// How many rows a page holds, once a page is shown.
    pub fn page_size(&self) -> Option<u32> {
        self.page.as_ref().map(|page| page.look.per_page)
    }

    /// The first row's name on the page shown.
    pub fn first_row_name(&self) -> Option<String> {
        let page = self.page.as_ref()?;
        let column = self.name_column?;
        page.rows.first()?.get(column)?.clone()
    }

    /// Opens the page size pick once the page line has been drawn, for pictures.
    pub fn open_page_size_for_scene(&mut self, cx: &mut Context<Self>) {
        self.pages.open_pick = true;
        cx.notify();
    }

    /// Puts the next page shown at `page`, for pictures.
    pub fn set_page_for_scene(&mut self, page: usize, cx: &mut Context<Self>) {
        self.pages.page = page.max(1);
        self.pages.shown = 0;
        cx.notify();
    }

    /// The pick for how many rows a page holds, made the first time the line is drawn.
    fn ensure_page_pick(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<PickList> {
        if let Some(pick) = self.pages.pick.clone() {
            return pick;
        }
        let choices = ListLook::PAGE_SIZES
            .iter()
            .map(|&rows| PickChoice::new(rows.to_string(), format!("{rows} per page")))
            .collect();
        let pick = cx.new(|cx| {
            PickList::new(window, cx)
                .compact()
                .with_no_none()
                .with_choices(choices)
        });
        let events = cx.subscribe(
            &pick,
            |this: &mut ListView, _, event: &PickListEvent, cx| {
                if let PickListEvent::Picked(Some(key)) = event
                    && let Ok(rows) = key.as_str().parse::<u32>()
                {
                    this.choose_page_size(rows, cx);
                }
            },
        );
        self.pages.pick = Some(pick.clone());
        self.pages.pick_events = Some(events);
        pick
    }

    /// Keeps `per_page` rows a page for this list, and shows the page that holds the first
    /// row of the page on screen.
    pub fn choose_page_size(&mut self, per_page: u32, cx: &mut Context<Self>) {
        if !ListLook::PAGE_SIZES.contains(&per_page) {
            return;
        }
        let Some(page) = self.page.as_ref() else {
            return;
        };
        let old_size = page.look.per_page;
        if per_page == old_size {
            return;
        }
        let Some(list) = self.list_id.clone() else {
            return;
        };
        let mut look = page.look.clone();
        look.per_page = per_page;
        let first_row = (self.pages.shown.max(1) - 1) as u64 * u64::from(old_size);
        let page_no = page_of_row(first_row, per_page);
        let old_page = self.pages.page;
        let old_cached = self.pages.per_page;
        let Some(store) = self.store.clone() else {
            return;
        };
        let Some(asked) = store.read(cx).arrange(&list, look, cx) else {
            return;
        };
        self.pages.per_page = Some(per_page);
        self.pages.page = page_no;
        self.pages.size_saves = self.pages.size_saves.wrapping_add(1);
        let attempt = self.pages.size_saves;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = asked.await;
            this.update(cx, |this, cx| {
                this.page_size_finished(&list, attempt, old_page, old_cached, result, cx)
            })
            .ok();
        })
        .detach();
    }

    /// Takes how saving a page size went, putting the page and size before back when it
    /// could not be saved.
    fn page_size_finished(
        &mut self,
        list: &str,
        attempt: u64,
        old_page: usize,
        old_cached: Option<u32>,
        result: anyhow::Result<blank_protocol::Arranged>,
        cx: &mut Context<Self>,
    ) {
        if self.list_id.as_deref() != Some(list) || self.pages.size_saves != attempt {
            return;
        }
        match result {
            Ok(arranged) if arranged.done => {
                tracing::info!(list, "a list's page size was chosen");
            }
            Ok(arranged) => {
                let words = arranged.refusal.unwrap_or_else(|| {
                    "This could not be saved, and nothing was changed.".to_string()
                });
                self.page_size_refused(old_page, old_cached, words, cx);
            }
            Err(_) => {
                tracing::warn!(list, "a list's page size did not go through");
                self.page_size_refused(
                    old_page,
                    old_cached,
                    "Blank could not save this. Nothing was changed.".to_string(),
                    cx,
                );
            }
        }
    }

    /// Puts the page asked for and the page size back after a size choice failed.
    fn page_size_refused(
        &mut self,
        old_page: usize,
        old_cached: Option<u32>,
        words: String,
        cx: &mut Context<Self>,
    ) {
        self.pages.page = old_page.max(1);
        self.pages.per_page = old_cached;
        self.tell(words, ToastTone::Bad, None, cx);
        cx.notify();
    }
}

/// How many pages a list of `total` matching rows has at `per_page` rows a page. Always at
/// least one.
pub fn page_count(total: u64, per_page: u32) -> usize {
    let per_page = u64::from(ListLook::page_rows(per_page));
    let pages = total.div_ceil(per_page.max(1));
    usize::try_from(pages.max(1)).unwrap_or(usize::MAX)
}

/// The 1-based page that holds the row at zero-based `row` when a page holds `per_page`
/// rows.
pub fn page_of_row(row: u64, per_page: u32) -> usize {
    let per_page = u64::from(ListLook::page_rows(per_page)).max(1);
    let page = row / per_page + 1;
    usize::try_from(page).unwrap_or(usize::MAX)
}

/// One mark in the row of page numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageMark {
    /// A page number a person can turn to.
    Number(usize),
    /// Numbers were left out here.
    Gap,
}

/// The page numbers to show for `page` of `pages`: all of them up to seven pages, and
/// after that the first, the last, the page shown and one on each side of it, with a gap
/// wherever numbers are left out.
pub fn page_marks(page: usize, pages: usize) -> Vec<PageMark> {
    let pages = pages.max(1);
    if pages <= 7 {
        return (1..=pages).map(PageMark::Number).collect();
    }
    let page = page.clamp(1, pages);
    let mut numbers = vec![1, pages];
    for near in [page.saturating_sub(1), page, page + 1] {
        if (1..=pages).contains(&near) {
            numbers.push(near);
        }
    }
    numbers.sort_unstable();
    numbers.dedup();
    let mut marks = Vec::with_capacity(numbers.len() + 2);
    let mut previous = 0;
    for number in numbers {
        if previous != 0 && number > previous + 1 {
            marks.push(PageMark::Gap);
        }
        marks.push(PageMark::Number(number));
        previous = number;
    }
    marks
}

/// The words that say where the person is in the list: `1 to 50 of 4,120`.
pub fn page_words(page: usize, per_page: u32, total: u64) -> String {
    let per_page = u64::from(ListLook::page_rows(per_page));
    let page = page.max(1) as u64;
    let first = (page - 1).saturating_mul(per_page) + 1;
    let last = page.saturating_mul(per_page).min(total);
    format!(
        "{} to {} of {}",
        grouped(first),
        grouped(last),
        grouped(total)
    )
}

#[cfg(test)]
mod tests {
    use super::{PageMark, page_count, page_marks, page_of_row, page_words};

    #[test]
    fn page_numbers_show_the_first_the_last_and_the_neighbours() {
        let numbers: Vec<PageMark> = (1..=7).map(PageMark::Number).collect();
        assert_eq!(page_marks(1, 7), numbers);
        assert_eq!(
            page_marks(7, 83),
            vec![
                PageMark::Number(1),
                PageMark::Gap,
                PageMark::Number(6),
                PageMark::Number(7),
                PageMark::Number(8),
                PageMark::Gap,
                PageMark::Number(83),
            ]
        );
        assert_eq!(
            page_marks(1, 8),
            vec![
                PageMark::Number(1),
                PageMark::Number(2),
                PageMark::Gap,
                PageMark::Number(8),
            ]
        );
        assert_eq!(
            page_marks(4, 8),
            vec![
                PageMark::Number(1),
                PageMark::Gap,
                PageMark::Number(3),
                PageMark::Number(4),
                PageMark::Number(5),
                PageMark::Gap,
                PageMark::Number(8),
            ]
        );
        assert_eq!(
            page_marks(83, 83),
            vec![
                PageMark::Number(1),
                PageMark::Gap,
                PageMark::Number(82),
                PageMark::Number(83),
            ]
        );
    }

    #[test]
    fn a_row_stays_on_the_page_that_holds_it_when_the_size_changes() {
        let first_row = 100;
        assert_eq!(page_of_row(first_row, 25), 5);
        assert_eq!(page_of_row(first_row, 50), 3);
        assert_eq!(page_of_row(first_row, 100), 2);
        assert_eq!(page_of_row(first_row, 200), 1);
        assert_eq!(page_of_row(0, 50), 1);
        assert_eq!(page_count(4_120, 50), 83);
        assert_eq!(page_count(4_120, 100), 42);
        assert_eq!(page_count(0, 50), 1);
        assert_eq!(page_words(1, 50, 4_120), "1 to 50 of 4,120");
        assert_eq!(page_words(83, 50, 4_120), "4,101 to 4,120 of 4,120");
        assert_eq!(page_words(1, 50, 41), "1 to 41 of 41");
    }
}
