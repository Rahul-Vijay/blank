use blank_theme::ActiveTheme;
use gpui::{
    AnyElement, App, ClickEvent, ElementId, IntoElement, RenderOnce, SharedString, Window, div,
    prelude::*, px,
};

use crate::TextStyles;

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

// Boxes line up by their edges, not by the text inside them, so smaller text beside
// larger text needs a lift to share its baseline. In Archivo a baseline sits
// (line height / 2 - 0.334 x size) above the bottom of its line.

/// Lifts 14 px text in a 20 px line onto the baseline of the 21 px title in its 28 px line.
const SCOPE_LIFT: f32 = 1.66;

/// Lifts 12 px text in a 16 px line onto the baseline of 14 px text in a 20 px line.
const COUNT_LIFT: f32 = 1.33;

/// The header at the top of a view: its title in large type, beside it the processes the
/// view is split into, and at the far end one line of context, optionally a field and an
/// action.
#[derive(IntoElement)]
pub struct ViewHeader {
    title: SharedString,
    scopes: Vec<HeaderScope>,
    views: Vec<HeaderScope>,
    aside: Option<SharedString>,
    field: Option<AnyElement>,
    action: Option<AnyElement>,
}

impl ViewHeader {
    /// Creates a new view header with the given title.
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            scopes: Vec::new(),
            views: Vec::new(),
            aside: None,
            field: None,
            action: None,
        }
    }

    /// Appends one of the processes the view is split into.
    pub fn scope(mut self, scope: HeaderScope) -> Self {
        self.scopes.push(scope);
        self
    }

    /// Appends one of the saved views offered beside the processes.
    pub fn view(mut self, view: HeaderScope) -> Self {
        self.views.push(view);
        self
    }

    /// One line of context at the far end of the header: the day, or what a list adds up to.
    pub fn aside(mut self, aside: impl Into<SharedString>) -> Self {
        self.aside = Some(aside.into());
        self
    }

    /// A control at the far end of the header, before the action.
    pub fn field(mut self, field: impl IntoElement) -> Self {
        self.field = Some(field.into_any_element());
        self
    }

    /// An action at the far end of the header, 12 after the field.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.action = Some(action.into_any_element());
        self
    }
}

impl RenderOnce for ViewHeader {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors;
        let ViewHeader {
            title,
            scopes,
            views,
            aside,
            field,
            action,
        } = self;
        let has_scopes = !scopes.is_empty();
        let has_views = !views.is_empty();
        let has_end = field.is_some() || action.is_some();
        let aside_at_end = aside.clone();

        div()
            .flex()
            .flex_row()
            .items_end()
            .gap(px(20.0))
            .pt(px(20.0))
            .pl(px(24.0))
            .pr(px(24.0))
            .pb(px(12.0))
            .child(
                div()
                    .flex_none()
                    .text_title()
                    .text_color(colors.ink)
                    .whitespace_nowrap()
                    .child(title),
            )
            .when(has_scopes || has_views, |this| {
                this.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_end()
                        .gap(px(16.0))
                        .min_w_0()
                        .overflow_hidden()
                        .pb(px(SCOPE_LIFT))
                        .children(scopes)
                        .when(has_scopes && has_views, |this| {
                            this.child(
                                div()
                                    .flex()
                                    .flex_none()
                                    .items_center()
                                    .h(px(20.0))
                                    .child(div().w(px(1.0)).h(px(16.0)).bg(colors.hairline_strong)),
                            )
                        })
                        .children(views),
                )
            })
            .when(!has_end, |this| {
                this.when_some(aside, |this, aside| {
                    this.child(
                        div()
                            .ml_auto()
                            .min_w_0()
                            .pb(px(SCOPE_LIFT))
                            .text_body()
                            .text_color(colors.ink_3)
                            .truncate()
                            .child(aside),
                    )
                })
            })
            .when(has_end, |this| {
                this.child(
                    div()
                        .ml_auto()
                        .flex()
                        .flex_row()
                        .items_end()
                        .gap(px(20.0))
                        .min_w_0()
                        .when_some(aside_at_end, |this, aside| {
                            this.child(
                                div()
                                    .min_w_0()
                                    .pb(px(SCOPE_LIFT))
                                    .text_body()
                                    .text_color(colors.ink_3)
                                    .truncate()
                                    .child(aside),
                            )
                        })
                        .child(
                            div()
                                .flex()
                                .flex_none()
                                .flex_row()
                                .items_end()
                                .gap(px(12.0))
                                .when_some(field, |this, field| this.child(field))
                                .when_some(action, |this, action| this.child(action)),
                        ),
                )
            })
    }
}

/// One of the processes a view is split into, as its header offers it.
#[derive(IntoElement)]
pub struct HeaderScope {
    id: ElementId,
    label: SharedString,
    count: Option<SharedString>,
    note: Option<SharedString>,
    chosen: bool,
    on_click: Option<ClickHandler>,
}

impl HeaderScope {
    /// Creates a new process with an element ID and its name.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            count: None,
            note: None,
            chosen: false,
            on_click: None,
        }
    }

    /// The small number after the name.
    pub fn count(mut self, count: impl Into<SharedString>) -> Self {
        self.count = Some(count.into());
        self
    }

    /// A quiet word after the name, such as `changed`.
    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.note = Some(note.into());
        self
    }

    /// Marks the process whose rows are shown.
    pub fn chosen(mut self, chosen: bool) -> Self {
        self.chosen = chosen;
        self
    }

    /// Registers a click handler for the process.
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for HeaderScope {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors;
        let HeaderScope {
            id,
            label,
            count,
            note,
            chosen,
            on_click,
        } = self;
        let name = div().child(label);
        let name = if chosen {
            name.text_strong().text_color(colors.ink)
        } else {
            name.text_body()
        };

        div()
            .id(id)
            .flex()
            .flex_none()
            .items_end()
            .gap(px(4.0))
            .whitespace_nowrap()
            .text_color(colors.ink_3)
            .cursor_pointer()
            .hover(move |style| style.text_color(colors.ink))
            .when_some(on_click, |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            })
            .child(name)
            .when_some(note, |this, note| {
                this.child(
                    div()
                        .pb(px(COUNT_LIFT))
                        .text_meta()
                        .text_color(colors.ink_3)
                        .child(note),
                )
            })
            .when_some(count, |this, count| {
                this.child(
                    div()
                        .pb(px(COUNT_LIFT))
                        .text_meta()
                        .text_color(colors.ink_3)
                        .child(count),
                )
            })
    }
}
