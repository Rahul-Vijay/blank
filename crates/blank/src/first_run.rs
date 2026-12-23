use std::{cell::RefCell, collections::HashMap};

use blank_theme::{ActiveTheme, ThemeColors};
use blank_ui::{
    Button, Logo, Mark, MarkKind, TextStyles, WorkingRing, WorkingRingSize,
    sizes::{CORNER_CONTAINER, CORNER_CONTROL, ROW_HEIGHT},
};
use gpui::{
    BoxShadow, ClickEvent, Context, Div, Entity, EventEmitter, FocusHandle, FontWeight, Hsla,
    IntoElement, KeyDownEvent, Render, Window, div, prelude::*, px, svg,
};

use crate::{
    ai_logo::{ai_logo, ai_name},
    bar::Bar,
};

/// The hint in the field while the first run asks the person to describe the business.
pub const DESCRIBE_HINT: &str = "What you do, and the apps you pay for today.";

/// The ring mark for a row waiting its turn: the shape of `MarkKind::Ring`.
const LATER_RING: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12"><circle cx="6" cy="6" r="4.25" fill="none" stroke="#000" stroke-width="1.5"/></svg>"##;

/// The shortest window in which the build and ready screens show the logo. Below this the
/// list fills the room and the logo would be cut off.
const LOGO_MIN_HEIGHT: f32 = 520.0;

/// What the first-run view tells the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FirstRunEvent {
    /// Connect, Sign in or Try again was clicked.
    Connect,
    /// Cancel was clicked.
    Cancel,
    /// Approve was clicked.
    Approve,
    /// Open Settings was clicked.
    OpenSettings,
    /// A row of offered AIs was clicked or picked with the keyboard. Carries its adapter name.
    Pick(String),
    /// Continue was clicked for the picked AI.
    Continue,
}

/// How one offered AI stands, as a choice row on the Connect step shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChoiceRow {
    /// The adapter's name, as the server calls it.
    pub adapter: String,
    /// The AI's own name as the server gives it.
    pub name: String,
    /// How the AI stands, in the short words at the end of the row.
    pub status: String,
}

/// What the one main button on the Connect step's choice does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChooseAction {
    /// Confirms the picked AI and goes on.
    Continue,
    /// Installs the picked AI.
    Connect,
    /// Signs in to the picked AI.
    SignIn,
}

/// The Connect step when more than one AI is offered: the AIs to choose from and the one
/// main button for the picked one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChooseState {
    /// Every offered AI, in the order offered.
    pub ais: Vec<ChoiceRow>,
    /// The adapter's name of the picked AI.
    pub chosen: String,
    /// The picked AI's own name as the server gives it.
    pub name: String,
    /// What the main button does.
    pub action: ChooseAction,
    /// Whether a pick is on its way to the server.
    pub picking: bool,
}

/// How connecting the AI stands.
#[derive(Clone, PartialEq, Eq)]
pub enum ConnectState {
    /// Blank is checking the AI.
    Checking,
    /// More than one AI is offered: the person chooses which one, in the state given.
    Choose(ChooseState),
    /// Blank can set the AI up.
    Offer {
        /// The AI's own name as the server gives it.
        name: String,
        /// Whether the button only signs in to the AI.
        sign_in_only: bool,
    },
    /// Blank is installing the AI's program.
    Installing {
        /// The AI's own name as the server gives it.
        name: String,
    },
    /// Blank waits for the person to sign in.
    SigningIn {
        /// The AI's own name as the server gives it.
        name: String,
    },
    /// Connecting failed, with a sentence saying why.
    Failed {
        /// The sentence shown to the person.
        sentence: String,
    },
    /// The AI needs something Blank cannot do by itself, with a sentence saying so.
    Other {
        /// The sentence shown to the person.
        sentence: String,
    },
}

/// How one row of a first-run list stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FirstRunRowState {
    /// Waiting its turn.
    Later,
    /// Being prepared now.
    Working,
    /// Prepared and waiting for a person.
    Prepared,
    /// Could not be prepared.
    Failed,
}

/// One row of a first-run list.
#[derive(Clone, PartialEq, Eq)]
pub struct FirstRunRow {
    /// How the row stands.
    pub state: FirstRunRowState,
    /// The words at the start of the row.
    pub words: String,
    /// The short text at the end of the row.
    pub beside: String,
}

/// What the first-run view shows.
#[derive(Clone, PartialEq, Eq)]
pub enum FirstRunScreen {
    /// Connect to the AI, in the state given.
    Connect(ConnectState),
    /// Ask the person to describe their business.
    Describe {
        /// A note shown under the sub, when there is one.
        note: Option<String>,
    },
    /// Blank is building the workspace, with the rows given.
    Build {
        /// The rows to show.
        rows: Vec<FirstRunRow>,
    },
    /// The workspace is ready to approve, with the rows given.
    Ready {
        /// The rows to show.
        rows: Vec<FirstRunRow>,
        /// Whether an approval is under way.
        approving: bool,
    },
}

/// The first-run screen: connect the AI, describe the business, then approve what was built.
pub struct FirstRunView {
    screen: FirstRunScreen,
    /// The window's bar, shown inside the Describe screen so the field sits under the words.
    bar: Option<Entity<Bar>>,
    /// One keyboard focus handle for each choice row, by adapter name.
    row_focus: RefCell<HashMap<String, FocusHandle>>,
}

impl EventEmitter<FirstRunEvent> for FirstRunView {}

impl Default for FirstRunView {
    fn default() -> Self {
        Self::new()
    }
}

impl FirstRunView {
    /// A first-run view that shows the AI is being checked until it is told otherwise.
    pub fn new() -> Self {
        Self {
            screen: FirstRunScreen::Connect(ConnectState::Checking),
            bar: None,
            row_focus: RefCell::new(HashMap::new()),
        }
    }

    /// Gives the view the window's bar, which the Describe screen places under its words.
    pub fn set_bar(&mut self, bar: Entity<Bar>, cx: &mut Context<Self>) {
        self.bar = Some(bar);
        cx.notify();
    }

    /// Shows `screen`.
    pub fn show(&mut self, screen: FirstRunScreen, cx: &mut Context<Self>) {
        self.screen = screen;
        cx.notify();
    }

    /// The screen the view holds, as last shown.
    pub fn screen(&self) -> &FirstRunScreen {
        &self.screen
    }

    /// The screen for building the workspace while the person waits.
    fn build(&self, rows: &[FirstRunRow], logo: bool, cx: &mut Context<Self>) -> Div {
        let colors = cx.theme().colors;
        column()
            .child(title("Building your workspace.", colors, logo))
            .child(sub("Add your own rules below while you wait.", colors))
            .child(list(rows, ListLook::Progress, colors))
    }

    /// The screen for approving the workspace once it is ready.
    fn ready(
        &self,
        rows: &[FirstRunRow],
        approving: bool,
        logo: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let colors = cx.theme().colors;
        let look = if approving {
            ListLook::Approved
        } else {
            ListLook::Waiting
        };
        let button = Button::new(
            "first-run-approve",
            if approving { "Approving" } else { "Approve" },
        )
        .working(approving)
        .on_click(cx.listener(|_, _, _, cx| cx.emit(FirstRunEvent::Approve)));
        column()
            .child(title("Your workspace is ready.", colors, logo))
            .child(list(rows, look, colors))
            .child(div().mt(px(22.0)).child(button))
    }

    /// The screen for describing the business.
    fn describe(&self, note: &Option<String>, cx: &mut Context<Self>) -> Div {
        let colors = cx.theme().colors;
        let mut page = div()
            .flex()
            .flex_col()
            .items_center()
            .w_full()
            .max_w(px(640.0))
            .child(title("Describe your business.", colors, true));
        if let Some(note) = note {
            page = page.child(
                div()
                    .mt(px(16.0))
                    .w_full()
                    .line_clamp(3)
                    .text_body()
                    .text_color(colors.ink)
                    .text_center()
                    .child(note.clone()),
            );
        }
        if let Some(bar) = &self.bar {
            page = page.child(div().mt(px(24.0)).w_full().child(bar.clone()));
        }
        page
    }

    /// The screens for connecting the AI.
    fn connect(&self, state: &ConnectState, window: &Window, cx: &mut Context<Self>) -> Div {
        let colors = cx.theme().colors;
        let heading = title("Blank, your AI workspace.", colors, true);

        match state {
            ConnectState::Checking => column()
                .child(heading)
                .child(ring_group("Checking your AI.", colors.soft)),
            ConnectState::Choose(choice) => self.choose(choice, heading, window, colors, cx),
            ConnectState::Offer { name, sign_in_only } => {
                let label = if *sign_in_only {
                    format!("Sign in to {name}")
                } else {
                    format!("Connect {name}")
                };
                let button = Button::new("first-run-connect", label)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(FirstRunEvent::Connect)));
                column()
                    .child(heading)
                    .child(div().mt(px(22.0)).child(button))
            }
            ConnectState::Installing { name } => {
                let cancel = Button::new("first-run-cancel", "Cancel")
                    .quiet()
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(FirstRunEvent::Cancel)));
                column()
                    .child(heading)
                    .child(ring_group(&format!("Installing {name}."), colors.ink))
                    .child(hint("This can take a few minutes.", 6.0, colors))
                    .child(div().mt(px(16.0)).child(cancel))
            }
            ConnectState::SigningIn { .. } => {
                let cancel = Button::new("first-run-cancel", "Cancel")
                    .quiet()
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(FirstRunEvent::Cancel)));
                column()
                    .child(heading)
                    .child(ring_group("Waiting for you to sign in.", colors.ink))
                    .child(hint(
                        "Sign in in your browser, then come back to this window.",
                        6.0,
                        colors,
                    ))
                    .child(div().mt(px(16.0)).child(cancel))
            }
            ConnectState::Failed { sentence: words } => {
                let button = Button::new("first-run-try-again", "Try again")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(FirstRunEvent::Connect)));
                column()
                    .child(heading)
                    .child(sentence(words, colors.bad))
                    .child(div().mt(px(22.0)).child(button))
            }
            ConnectState::Other { sentence: words } => {
                let button = Button::new("first-run-open-settings", "Open Settings")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(FirstRunEvent::OpenSettings)));
                column()
                    .child(heading)
                    .child(sentence(words, colors.soft))
                    .child(div().mt(px(22.0)).child(button))
            }
        }
    }

    /// The Connect step with more than one AI offered: a quiet line, one clickable row per
    /// AI in order, and the one main button for the picked AI under them.
    fn choose(
        &self,
        choice: &ChooseState,
        heading: Div,
        window: &Window,
        colors: ThemeColors,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut rows = div()
            .w_full()
            .mt(px(22.0))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .p(px(3.0))
            .border_1()
            .border_color(colors.line)
            .rounded(px(CORNER_CONTAINER));
        for (index, row) in choice.ais.iter().enumerate() {
            let picked = row.adapter == choice.chosen;
            let focus = self.row_focus(&row.adapter, cx);
            let focused = focus.is_focused(window);
            let click_focus = focus.clone();
            let click_adapter = row.adapter.clone();
            let key_adapter = row.adapter.clone();
            let mut item = div()
                .id(("first-run-ai", index))
                .flex()
                .items_center()
                .h(px(44.0))
                .px(px(10.0))
                .gap(px(12.0))
                .rounded(px(CORNER_CONTROL))
                .cursor_pointer()
                .track_focus(&focus)
                .on_click(cx.listener(move |_, _: &ClickEvent, window, cx| {
                    click_focus.focus(window, cx);
                    cx.emit(FirstRunEvent::Pick(click_adapter.clone()));
                }))
                .on_key_down(cx.listener(move |_, event: &KeyDownEvent, _, cx| {
                    if activates_row(event) {
                        cx.emit(FirstRunEvent::Pick(key_adapter.clone()));
                        cx.stop_propagation();
                    }
                }))
                .when(picked, |this| this.bg(colors.pick))
                .when(!picked, |this| {
                    this.hover(move |style| style.bg(colors.hover))
                });
            if focused {
                item = item.shadow(vec![
                    BoxShadow::new(px(0.0), px(0.0), colors.halo).spread_radius(px(3.0)),
                ]);
            }
            let shown_name = ai_name(&row.adapter).unwrap_or(row.name.as_str());
            rows = rows.child(
                item.child(ai_logo(&row.adapter, px(20.0), colors))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_body()
                            .text_color(colors.ink)
                            .child(shown_name.to_string()),
                    )
                    .child(
                        div()
                            .flex_none()
                            .whitespace_nowrap()
                            .text_meta()
                            .text_color(colors.soft)
                            .child(row.status.clone()),
                    ),
            );
        }

        let name = ai_name(&choice.chosen).unwrap_or(choice.name.as_str());
        let label = match choice.action {
            ChooseAction::Continue => format!("Continue with {name}"),
            ChooseAction::Connect => format!("Connect {name}"),
            ChooseAction::SignIn => format!("Sign in to {name}"),
        };
        let action = choice.action;
        let button = Button::new("first-run-connect", label)
            .working(choice.picking)
            .on_click(cx.listener(move |_, _, _, cx| {
                cx.emit(match action {
                    ChooseAction::Continue => FirstRunEvent::Continue,
                    ChooseAction::Connect | ChooseAction::SignIn => FirstRunEvent::Connect,
                });
            }));
        column()
            .child(heading)
            .child(sub("Choose your AI.", colors))
            .child(rows)
            .child(div().mt(px(22.0)).child(button))
    }

    /// The keyboard focus handle of one choice row, made the first time it is shown.
    fn row_focus(&self, adapter: &str, cx: &mut Context<Self>) -> FocusHandle {
        let mut handles = self.row_focus.borrow_mut();
        handles
            .entry(adapter.to_string())
            .or_insert_with(|| cx.focus_handle().tab_stop(true))
            .clone()
    }
}

/// Whether a key press picks the focused choice row.
fn activates_row(event: &KeyDownEvent) -> bool {
    let modifiers = &event.keystroke.modifiers;
    if modifiers.platform || modifiers.control || modifiers.alt {
        return false;
    }
    matches!(event.keystroke.key.as_str(), "enter" | "space")
}

impl Render for FirstRunView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let logo = f32::from(window.viewport_size().height) >= LOGO_MIN_HEIGHT;
        let content = match &self.screen {
            FirstRunScreen::Connect(state) => self.connect(state, window, cx),
            FirstRunScreen::Describe { note } => self.describe(note, cx),
            FirstRunScreen::Build { rows } => self.build(rows, logo, cx),
            FirstRunScreen::Ready { rows, approving } => self.ready(rows, *approving, logo, cx),
        };
        room(content)
    }
}

/// The room the view is given: one column centred left to right and top to bottom, cut to fit.
fn room(content: Div) -> Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .overflow_hidden()
        .px(px(24.0))
        .child(content)
}

/// The centred column everything sits in.
fn column() -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .w_full()
        .max_w(px(416.0))
}

/// The heading: Blank's lockup 32 px above the title line in the large first-run size,
/// when `logo` is true.
fn title(text: &str, colors: ThemeColors, logo: bool) -> Div {
    let mut heading = div().flex().flex_col().items_center();
    if logo {
        heading = heading.child(div().mb(px(32.0)).child(Logo::new()));
    }
    heading.child(
        div()
            .text_hello()
            .text_color(colors.ink)
            .text_center()
            .child(text.to_string()),
    )
}

/// The sub line, centred 6 px under the title.
fn sub(text: &str, colors: ThemeColors) -> Div {
    div()
        .mt(px(6.0))
        .text_body()
        .text_color(colors.soft)
        .text_center()
        .child(text.to_string())
}

/// The turning ring with a line beside it, centred as one group 22 px under the title.
fn ring_group(line: &str, colour: Hsla) -> Div {
    div()
        .mt(px(22.0))
        .flex()
        .items_center()
        .gap(px(8.0))
        .child(WorkingRing::new(WorkingRingSize::Small))
        .child(div().text_body().text_color(colour).child(line.to_string()))
}

/// A quiet meta line `top` pixels under what is above it.
fn hint(text: &str, top: f32, colors: ThemeColors) -> Div {
    div()
        .mt(px(top))
        .text_meta()
        .text_color(colors.soft)
        .text_center()
        .child(text.to_string())
}

/// A sentence under the title, at most 416 px wide and wrapped.
fn sentence(text: &str, colour: Hsla) -> Div {
    div()
        .mt(px(22.0))
        .max_w(px(416.0))
        .text_body()
        .text_color(colour)
        .text_center()
        .child(text.to_string())
}

/// How a first-run list is shown: while work goes on, waiting for a yes, or after a yes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ListLook {
    /// Work is under way.
    Progress,
    /// The AI prepared the rows and they wait for a yes.
    Waiting,
    /// The rows were approved.
    Approved,
}

/// The list of rows, at most 416 px wide and 22 px under what is above it.
fn list(rows: &[FirstRunRow], look: ListLook, colors: ThemeColors) -> Div {
    let (shown, more) = if rows.len() > 6 {
        (&rows[..5], Some(rows.len() - 5))
    } else {
        (rows, None)
    };
    let waiting = look == ListLook::Waiting;
    let line = if waiting {
        colors.wait_line
    } else {
        colors.line
    };
    let mut list = div()
        .w_full()
        .max_w(px(416.0))
        .mt(px(22.0))
        .border_1()
        .border_color(line)
        .when(waiting, |this| this.bg(colors.wait_fill))
        .rounded(px(CORNER_CONTAINER))
        .overflow_hidden();
    for (index, row) in shown.iter().enumerate() {
        list = list.child(list_row(row, index, look, line, colors));
    }
    if let Some(more) = more {
        list = list.child(
            div()
                .flex()
                .items_center()
                .h(px(24.0))
                .px(px(14.0))
                .border_t_1()
                .border_color(line)
                .text_meta()
                .text_color(colors.soft)
                .child(format!("and {more} more")),
        );
    }
    list
}

/// One row of a list, 34 px high.
fn list_row(
    row: &FirstRunRow,
    index: usize,
    look: ListLook,
    line: Hsla,
    colors: ThemeColors,
) -> Div {
    let approved = look == ListLook::Approved;
    let (mark, words_colour, words_weight, beside_colour) = match row.state {
        FirstRunRowState::Later => (
            svg()
                .data(LATER_RING)
                .flex_none()
                .size(px(12.0))
                .text_color(colors.edge)
                .into_any_element(),
            colors.soft,
            FontWeight::NORMAL,
            colors.soft,
        ),
        FirstRunRowState::Working => (
            WorkingRing::new(WorkingRingSize::Small).into_any_element(),
            colors.ink,
            FontWeight::MEDIUM,
            colors.soft,
        ),
        FirstRunRowState::Prepared => {
            let mark = if approved {
                svg()
                    .data(LATER_RING)
                    .flex_none()
                    .size(px(12.0))
                    .text_color(colors.ink)
                    .into_any_element()
            } else {
                Mark::new(MarkKind::Ring).into_any_element()
            };
            let colour = if approved { colors.ink } else { colors.wait };
            let beside = if approved { colors.soft } else { colors.wait };
            (mark, colour, FontWeight::NORMAL, beside)
        }
        FirstRunRowState::Failed => (
            Mark::new(MarkKind::Fail).into_any_element(),
            colors.ink,
            FontWeight::NORMAL,
            colors.soft,
        ),
    };

    div()
        .flex()
        .flex_none()
        .items_center()
        .h(px(ROW_HEIGHT))
        .px(px(14.0))
        .gap(px(12.0))
        .when(row.state == FirstRunRowState::Working, |this| {
            this.bg(colors.band)
        })
        .when(
            row.state == FirstRunRowState::Prepared && look == ListLook::Progress,
            |this| this.bg(colors.wait_fill),
        )
        .when(index > 0, |this| this.border_t_1().border_color(line))
        .child(div().flex_none().size(px(12.0)).child(mark))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_body()
                .font_weight(words_weight)
                .text_color(words_colour)
                .child(row.words.clone()),
        )
        .child(
            div()
                .flex_none()
                .whitespace_nowrap()
                .text_meta()
                .text_color(beside_colour)
                .child(row.beside.clone()),
        )
}
