use blank_theme::{ActiveTheme, ThemeColors};
use blank_ui::{Button, TextStyles, WorkingRing, WorkingRingSize};
use gpui::{Context, Div, EventEmitter, Hsla, IntoElement, Render, Window, div, prelude::*, px};

/// What the first-run view tells the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FirstRunEvent {
    /// Connect, Sign in or Try again was clicked.
    Connect,
    /// Cancel was clicked.
    Cancel,
    /// Approve was clicked.
    Approve,
    /// Open Settings was clicked.
    OpenSettings,
}

/// How connecting the AI stands.
#[derive(Clone, PartialEq, Eq)]
pub enum ConnectState {
    /// Blank is checking the AI.
    Checking,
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
}

/// The first-run screen: connect the AI, describe the business, then approve what was built.
pub struct FirstRunView {
    screen: FirstRunScreen,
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
        }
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

    /// The screen for describing the business.
    fn describe(&self, note: &Option<String>, cx: &mut Context<Self>) -> Div {
        let colors = cx.theme().colors;
        let mut page = column()
            .child(title("Describe your business.", colors))
            .child(sub("What you do, and the apps you pay for today.", colors));
        if let Some(note) = note {
            page = page.child(
                div()
                    .mt(px(16.0))
                    .max_w(px(416.0))
                    .line_clamp(3)
                    .text_body()
                    .text_color(colors.ink)
                    .text_center()
                    .child(note.clone()),
            );
        }
        page
    }

    /// The screens for connecting the AI.
    fn connect(&self, state: &ConnectState, cx: &mut Context<Self>) -> Div {
        let colors = cx.theme().colors;
        let heading = title("Blank, your AI workspace.", colors);

        match state {
            ConnectState::Checking => column()
                .child(heading)
                .child(ring_group("Checking your AI.", colors.ink_2)),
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
                    .text()
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(FirstRunEvent::Cancel)));
                column()
                    .child(heading)
                    .child(ring_group(&format!("Installing {name}."), colors.ink))
                    .child(hint("This can take a few minutes.", 6.0, colors))
                    .child(div().mt(px(16.0)).child(cancel))
            }
            ConnectState::SigningIn { .. } => {
                let cancel = Button::new("first-run-cancel", "Cancel")
                    .text()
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
                    .child(sentence(words, colors))
                    .child(div().mt(px(22.0)).child(button))
            }
            ConnectState::Other { sentence: words } => {
                let button = Button::new("first-run-open-settings", "Open Settings")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(FirstRunEvent::OpenSettings)));
                column()
                    .child(heading)
                    .child(sentence(words, colors))
                    .child(div().mt(px(22.0)).child(button))
            }
        }
    }
}

impl Render for FirstRunView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = match &self.screen {
            FirstRunScreen::Connect(state) => self.connect(state, cx),
            FirstRunScreen::Describe { note } => self.describe(note, cx),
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

/// The title line in the large first-run size.
fn title(text: &str, colors: ThemeColors) -> Div {
    div()
        .text_hello()
        .text_color(colors.ink)
        .text_center()
        .child(text.to_string())
}

/// The sub line, centred 6 px under the title.
fn sub(text: &str, colors: ThemeColors) -> Div {
    div()
        .mt(px(6.0))
        .text_body()
        .text_color(colors.ink_2)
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
        .child(WorkingRing::new(WorkingRingSize::Large))
        .child(div().text_body().text_color(colour).child(line.to_string()))
}

/// A quiet meta line `top` pixels under what is above it.
fn hint(text: &str, top: f32, colors: ThemeColors) -> Div {
    div()
        .mt(px(top))
        .text_meta()
        .text_color(colors.ink_3)
        .text_center()
        .child(text.to_string())
}

/// A sentence under the title, at most 416 px wide and wrapped.
fn sentence(text: &str, colors: ThemeColors) -> Div {
    div()
        .mt(px(22.0))
        .max_w(px(416.0))
        .text_body()
        .text_color(colors.ink_2)
        .text_center()
        .child(text.to_string())
}
