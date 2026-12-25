use std::cell::RefCell;
use std::rc::Rc;

use blank_theme::ActiveTheme;
use gpui::{
    AnyElement, App, Bounds, ClickEvent, ElementId, FontWeight, IntoElement, Pixels, RenderOnce,
    SharedString, Window, WindowControlArea, canvas, div, prelude::*, px,
};

use crate::sizes::TOP_BAR_HEIGHT;
use crate::{Badge, Button, Logo, Mark, MarkKind, TextStyles, TooltipExt};

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// Horizontal inset reserved for macOS traffic lights.
const MACOS_INSET: f32 = 88.0;

/// The height of the logo in the top bar: 18 px, so each cell of the mark is 3 px.
const LOGO_HEIGHT: f32 = 18.0;

/// How far the logo and the beta label sit apart.
const BRAND_GAP: f32 = 8.0;

/// How far the brand sits before the first mark.
const BRAND_MARGIN: f32 = 16.0;

/// How far apart the steps of a [`TopBarStep`] row sit.
const STEP_GAP: f32 = 28.0;

/// How far a step's number or check sits from its word.
const STEP_MARK_GAP: f32 = 7.0;

/// The gear outline for the Settings button: 16 px square, drawn with a 1.5 px stroke.
const GEAR: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M6.94 1.69 L9.06 1.69 L9.02 3.57 A4.55 4.55 0 0 1 11.33 4.90 L12.94 3.93 L13.99 5.76 L12.35 6.67 A4.55 4.55 0 0 1 12.35 9.33 L13.99 10.24 L12.94 12.07 L11.33 11.10 A4.55 4.55 0 0 1 9.02 12.43 L9.06 14.31 L6.94 14.31 L6.98 12.43 A4.55 4.55 0 0 1 4.67 11.10 L3.06 12.07 L2.01 10.24 L3.65 9.33 A4.55 4.55 0 0 1 3.65 6.67 L2.01 5.76 L3.06 3.93 L4.67 4.90 A4.55 4.55 0 0 1 6.98 3.57 Z" fill="none" stroke="#000" stroke-width="1.5" stroke-linejoin="round"/><circle cx="8" cy="8" r="2" fill="none" stroke="#000" stroke-width="1.5"/></svg>"##;

/// Where one step of a [`TopBarStep`] row stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StepState {
    /// Still ahead.
    #[default]
    Later,
    /// The step under way.
    Now,
    /// Finished.
    Done,
}

/// One step in a row of steps in the [`TopBar`].
#[derive(IntoElement)]
pub struct TopBarStep {
    word: SharedString,
    state: StepState,
    number: usize,
}

impl TopBarStep {
    /// Creates a new step with its word, still ahead.
    pub fn new(word: impl Into<SharedString>) -> Self {
        Self {
            word: word.into(),
            state: StepState::Later,
            number: 1,
        }
    }

    /// Sets where the step stands.
    pub fn state(mut self, state: StepState) -> Self {
        self.state = state;
        self
    }

    /// Sets the number shown before the word.
    fn number(mut self, number: usize) -> Self {
        self.number = number;
        self
    }
}

impl RenderOnce for TopBarStep {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors;
        let TopBarStep {
            word,
            state,
            number,
        } = self;
        let text_color = match state {
            StepState::Later => colors.soft,
            StepState::Now => colors.ink,
            StepState::Done => colors.ink,
        };

        div()
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(STEP_MARK_GAP))
            .h_full()
            .text_strong()
            .text_color(text_color)
            .whitespace_nowrap()
            .child(match state {
                StepState::Done => Mark::new(MarkKind::Check).into_any_element(),
                StepState::Later | StepState::Now => div()
                    .text_body()
                    .text_color(text_color)
                    .child(number.to_string())
                    .into_any_element(),
            })
            .child(word)
            .when(state == StepState::Now, |this| {
                this.child(
                    div()
                        .absolute()
                        .left(px(0.0))
                        .right(px(0.0))
                        .bottom(px(-1.0))
                        .h(px(2.0))
                        .bg(colors.ink),
                )
            })
    }
}

/// Where the top bar and its marks were drawn, in window coordinates.
#[derive(Clone, Debug, Default)]
pub struct TopBarBounds {
    inner: Rc<RefCell<TopBarBoundsState>>,
}

#[derive(Debug, Default)]
struct TopBarBoundsState {
    bar: Option<Bounds<Pixels>>,
    row: Option<Bounds<Pixels>>,
    marks: Vec<Option<Bounds<Pixels>>>,
}

impl TopBarBounds {
    /// Creates an empty record of where the top bar and its marks are drawn.
    pub fn new() -> Self {
        Self::default()
    }

    /// Where the whole bar was drawn.
    pub fn bar(&self) -> Option<Bounds<Pixels>> {
        self.inner.borrow().bar
    }

    /// Where the clipped row that holds the marks was drawn.
    pub fn row(&self) -> Option<Bounds<Pixels>> {
        self.inner.borrow().row
    }

    /// Where the mark at `index` in the bar was drawn.
    pub fn mark(&self, index: usize) -> Option<Bounds<Pixels>> {
        self.inner.borrow().marks.get(index).copied().flatten()
    }

    fn set_bar(&self, bounds: Bounds<Pixels>) {
        self.inner.borrow_mut().bar = Some(bounds);
    }

    fn set_row(&self, bounds: Bounds<Pixels>) {
        self.inner.borrow_mut().row = Some(bounds);
    }

    fn set_mark(&self, index: usize, bounds: Bounds<Pixels>) {
        let mut inner = self.inner.borrow_mut();
        if inner.marks.len() <= index {
            inner.marks.resize(index + 1, None);
        }
        inner.marks[index] = Some(bounds);
    }

    fn clear_marks(&self) {
        self.inner.borrow_mut().marks.clear();
    }
}

/// The top bar: a draggable strip holding either the workspace's logo, beta label, view
/// marks and at most one notice at its right end, or a centred row of steps.
#[derive(IntoElement, Default)]
pub struct TopBar {
    brand: bool,
    marks: Vec<TopBarMark>,
    steps: Vec<TopBarStep>,
    notice: Option<TopBarNotice>,
    aside: Option<SharedString>,
    settings: bool,
    settings_active: bool,
    on_settings_click: Option<ClickHandler>,
    bounds: Option<TopBarBounds>,
}

impl TopBar {
    /// Creates an empty top bar.
    pub fn new() -> Self {
        Self::default()
    }

    /// Shows Blank's logo with the beta label at the left of the bar. A bar of steps
    /// never shows them.
    pub fn brand(mut self) -> Self {
        self.brand = true;
        self
    }

    /// Appends a clickable mark to the bar.
    pub fn mark(mut self, mark: TopBarMark) -> Self {
        self.marks.push(mark);
        self
    }

    /// Appends one step to the bar's row of steps.
    pub fn step(mut self, step: TopBarStep) -> Self {
        self.steps.push(step);
        self
    }

    /// Puts one clickable notice at the right end of the bar.
    pub fn notice(mut self, notice: TopBarNotice) -> Self {
        self.notice = Some(notice);
        self
    }

    /// Puts a quiet line of context at the right end of the bar, before the Settings button.
    pub fn aside(mut self, aside: impl Into<SharedString>) -> Self {
        self.aside = Some(aside.into());
        self
    }

    /// Shows the Settings button at the far right of the bar, marked as the current place
    /// while `active` is true.
    pub fn settings(mut self, active: bool) -> Self {
        self.settings = true;
        self.settings_active = active;
        self
    }

    /// Records where the bar, its marks row and its marks are drawn.
    pub fn record_tabs(mut self, bounds: TopBarBounds) -> Self {
        self.bounds = Some(bounds);
        self
    }

    /// Registers a click handler for the Settings button.
    pub fn on_settings_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_settings_click = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for TopBar {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors;
        let leading_inset = if cfg!(target_os = "macos") {
            px(MACOS_INSET)
        } else {
            px(16.0)
        };
        let TopBar {
            brand,
            marks,
            steps,
            notice,
            aside,
            settings,
            settings_active,
            on_settings_click,
            bounds,
        } = self;
        let has_steps = !steps.is_empty();
        let notice = if has_steps { None } else { notice };
        let has_notice = notice.is_some();
        let marks = if has_steps { Vec::new() } else { marks };
        let aside = if has_steps { None } else { aside };
        let show_brand = brand && !has_steps;
        if has_steps && let Some(bounds) = bounds.as_ref() {
            bounds.clear_marks();
        }

        let marks: Vec<AnyElement> = marks
            .into_iter()
            .enumerate()
            .map(|(index, mark)| {
                let mut wrapper = div().relative().flex_none().h_full().child(mark);
                if let Some(bounds) = bounds.as_ref() {
                    let cell = bounds.clone();
                    wrapper = wrapper.child(
                        canvas(
                            move |bounds, _, _| cell.set_mark(index, bounds),
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full(),
                    );
                }
                wrapper.into_any_element()
            })
            .collect();

        let mut row = div()
            .relative()
            .flex()
            .flex_row()
            .items_stretch()
            .gap(px(22.0))
            .h_full()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .children(marks);
        if let Some(bounds) = bounds.as_ref() {
            let cell = bounds.clone();
            row = row.child(
                canvas(move |bounds, _, _| cell.set_row(bounds), |_, _, _, _| {})
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
            );
        }

        let mut bar = div()
            .relative()
            .flex()
            .flex_row()
            .items_stretch()
            .when(has_notice, |this| this.gap(px(2.0)))
            .w_full()
            .h(px(TOP_BAR_HEIGHT))
            .bg(colors.bg)
            .border_b_1()
            .border_color(colors.line)
            .pl(leading_inset)
            .pr(px(16.0))
            .window_control_area(WindowControlArea::Drag)
            .when(show_brand, |this| {
                this.child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(BRAND_GAP))
                        .mr(px(BRAND_MARGIN))
                        .h_full()
                        .child(Logo::new().height(LOGO_HEIGHT))
                        .child(
                            div()
                                .flex_none()
                                .text_body()
                                .text_color(colors.soft)
                                .whitespace_nowrap()
                                .child("(beta)"),
                        ),
                )
            })
            .child(row)
            .when_some(notice, |this, notice| this.child(notice))
            .when_some(aside, |this, aside| {
                this.child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .h_full()
                        .ml(px(12.0))
                        .text_body()
                        .text_color(colors.soft)
                        .whitespace_nowrap()
                        .child(aside),
                )
            })
            .when(has_steps, |this| {
                this.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .bottom_0()
                        .flex()
                        .flex_row()
                        .items_stretch()
                        .justify_center()
                        .gap(px(STEP_GAP))
                        .overflow_hidden()
                        .children(
                            steps
                                .into_iter()
                                .enumerate()
                                .map(|(index, step)| step.number(index + 1)),
                        ),
                )
            })
            .when(settings, |this| {
                let mut button = Button::new("top-bar-settings-button", "")
                    .quiet()
                    .icon_only(GEAR);
                if let Some(handler) = on_settings_click {
                    button = button.on_click(move |event, window, cx| handler(event, window, cx));
                }
                this.child(
                    div()
                        .relative()
                        .flex()
                        .flex_none()
                        .items_center()
                        .h_full()
                        .ml(px(8.0))
                        .when(settings_active, |this| {
                            this.child(
                                div()
                                    .absolute()
                                    .left(px(4.0))
                                    .right(px(4.0))
                                    .bottom(px(-1.0))
                                    .h(px(2.0))
                                    .bg(colors.ink),
                            )
                        })
                        .child(
                            div()
                                .id("top-bar-settings")
                                .with_tooltip("Settings")
                                .child(button),
                        ),
                )
            });
        if let Some(bounds) = bounds.as_ref() {
            let cell = bounds.clone();
            bar = bar.child(
                canvas(move |bounds, _, _| cell.set_bar(bounds), |_, _, _, _| {})
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
            );
        }
        bar
    }
}

/// One clickable notice at the right end of the [`TopBar`]: a look mark, a few words and
/// an optional button beside them.
#[derive(IntoElement)]
pub struct TopBarNotice {
    id: ElementId,
    words: SharedString,
    on_click: Option<ClickHandler>,
    button: Option<Button>,
}

impl TopBarNotice {
    /// Creates a new notice with an element ID and its words.
    pub fn new(id: impl Into<ElementId>, words: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            words: words.into(),
            on_click: None,
            button: None,
        }
    }

    /// Registers a click handler for the notice.
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }

    /// Puts a button beside the notice's words.
    pub fn button(mut self, button: Button) -> Self {
        self.button = Some(button);
        self
    }
}

impl RenderOnce for TopBarNotice {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors;
        let TopBarNotice {
            id,
            words,
            on_click,
            button,
        } = self;

        div()
            .id(id)
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.0))
            .pl(px(10.0))
            .h_full()
            .text_strong()
            .text_color(colors.soft)
            .whitespace_nowrap()
            .cursor_pointer()
            .hover(move |style| style.text_color(colors.ink))
            .when_some(on_click, |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            })
            .child(Mark::new(MarkKind::Look))
            .child(div().flex_none().child(words))
            .when_some(button, |this, button| this.child(button))
    }
}

/// One clickable view mark in the [`TopBar`].
#[derive(IntoElement)]
pub struct TopBarMark {
    id: ElementId,
    label: SharedString,
    count: Option<SharedString>,
    pencil_count: bool,
    badge: Option<u64>,
    active: bool,
    on_click: Option<ClickHandler>,
}

impl TopBarMark {
    /// Creates a new mark with an element ID and label.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            count: None,
            pencil_count: false,
            badge: None,
            active: false,
            on_click: None,
        }
    }

    /// The small number after the name.
    pub fn count(mut self, count: impl Into<SharedString>) -> Self {
        self.count = Some(count.into());
        self
    }

    /// Draws the count in the pencil colour.
    pub fn pencil_count(mut self) -> Self {
        self.pencil_count = true;
        self
    }

    /// Shows a round prepared-tone badge after the name in place of the quiet count.
    pub fn badge(mut self, count: u64) -> Self {
        self.badge = Some(count);
        self
    }

    /// Marks the view that is open.
    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    /// Registers a click handler for the mark.
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for TopBarMark {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors;
        let TopBarMark {
            id,
            label,
            count,
            pencil_count,
            badge,
            active,
            on_click,
        } = self;
        let text_color = if active { colors.ink } else { colors.soft };

        div()
            .id(id)
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.0))
            .h_full()
            .text_strong()
            .text_color(text_color)
            .cursor_pointer()
            .hover(move |style| style.text_color(colors.ink))
            .when_some(on_click, |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            })
            .child(label)
            .when_some(badge, |this, count| {
                this.child(Badge::new(count).prepared())
            })
            .when(badge.is_none(), |this| {
                this.when_some(count, |this, count| {
                    this.child(
                        div()
                            .text_meta()
                            .when(pencil_count, |this| this.font_weight(FontWeight::SEMIBOLD))
                            .text_color(if pencil_count {
                                colors.wait
                            } else {
                                colors.soft
                            })
                            .child(count),
                    )
                })
            })
            .when(active, |this| {
                this.child(
                    div()
                        .absolute()
                        .left(px(0.0))
                        .right(px(0.0))
                        .bottom(px(-1.0))
                        .h(px(2.0))
                        .bg(colors.ink),
                )
            })
    }
}
