use blank_core::AiState;
use blank_theme::ActiveTheme;
use blank_ui::{BackLink, Button, Mark, MarkKind, TextStyles};
use gpui::{
    Context, Div, EventEmitter, Hsla, IntoElement, Render, ScrollHandle, SharedString, Window, div,
    prelude::*, px,
};

/// What the Settings view tells the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingsEvent {
    /// The back link was clicked.
    Back,
    /// `Check again` was clicked.
    CheckAgain,
}

/// The values the Settings view shows, given again whenever the store changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsValues {
    /// Whether Blank is connected to its server.
    pub connected: bool,
    /// How the AI stands, once the server has said.
    pub ai: Option<AiDetails>,
    /// Whether an ask to look again is under way.
    pub checking: bool,
}

/// What the Settings view is told about the AI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AiDetails {
    /// The AI's name as a person knows it.
    pub name: String,
    /// The AI's version, when it is known.
    pub version: Option<String>,
    /// How it stands.
    pub state: AiState,
    /// The line a person types to sign in, when there is one.
    pub sign_in: Option<String>,
}

/// Settings: how the AI on this computer stands and what to do about it.
pub struct SettingsView {
    /// The name of the place the back link returns to.
    back: SharedString,
    values: SettingsValues,
    scroll: ScrollHandle,
}

impl EventEmitter<SettingsEvent> for SettingsView {}

impl SettingsView {
    /// A Settings view whose back link names `back`. Until it is given values it shows that
    /// Blank is not connected.
    pub fn new(back: impl Into<SharedString>) -> Self {
        Self {
            back: back.into(),
            values: SettingsValues {
                connected: false,
                ai: None,
                checking: false,
            },
            scroll: ScrollHandle::new(),
        }
    }

    /// Shows freshly given values.
    pub fn show(&mut self, values: SettingsValues, cx: &mut Context<Self>) {
        self.values = values;
        cx.notify();
    }

    /// A `Check again` button. While a look again is under way it reads `Checking` and is
    /// disabled. With `text`, it is the quiet link style.
    fn check_again(&self, text: bool, cx: &mut Context<Self>) -> Button {
        let mut button = Button::new(
            "settings-check-again",
            if self.values.checking {
                "Checking"
            } else {
                "Check again"
            },
        )
        .disabled(self.values.checking)
        .on_click(cx.listener(|_, _, _, cx| cx.emit(SettingsEvent::CheckAgain)));
        if text {
            button = button.text();
        }
        button
    }

    /// Help under the second line: a sentence, then a line to type in its own box when there is
    /// one, then the note about coming back.
    fn help(&self, sentence: &str, line: Option<&str>, cx: &mut Context<Self>) -> Div {
        let colors = cx.theme().colors;
        let mut help = div()
            .flex()
            .flex_col()
            .mt(px(8.0))
            .max_w(px(560.0))
            .text_body()
            .text_color(colors.ink_2)
            .child(sentence.to_string());
        if let Some(line) = line {
            help = help.child(
                div()
                    .self_start()
                    .mt(px(8.0))
                    .py(px(6.0))
                    .px(px(10.0))
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(colors.hairline)
                    .bg(colors.raised)
                    .whitespace_nowrap()
                    .text_strong()
                    .text_color(colors.ink)
                    .child(line.to_string()),
            );
        }
        help.child(
            div()
                .mt(px(8.0))
                .text_meta()
                .text_color(colors.ink_3)
                .child("Blank checks again when you come back to this window."),
        )
    }

    /// The AI's row. The view shows it under the group head; the picture tool stacks rows of
    /// several views to show every state.
    pub fn row(&self, cx: &mut Context<Self>) -> Div {
        let colors = cx.theme().colors;
        let base = || {
            div()
                .flex_none()
                .flex()
                .items_start()
                .gap(px(12.0))
                .min_h(px(68.0))
                .py(px(14.0))
                .px(px(24.0))
                .border_t_1()
                .border_color(colors.hairline)
        };

        if !self.values.connected {
            return base().child(
                div()
                    .pl(px(24.0))
                    .text_body()
                    .text_color(colors.ink_3)
                    .child("Blank is not connected to its workspace, so it cannot check your AI."),
            );
        }

        let Some(ai) = &self.values.ai else {
            return base().child(
                div()
                    .pl(px(24.0))
                    .text_body()
                    .text_color(colors.ink_3)
                    .child("Checking your AI."),
            );
        };

        let name = ai.name.as_str();
        let version = ai.version.as_deref().filter(|version| !version.is_empty());
        let (kind, line, line_colour, help, button): (
            MarkKind,
            String,
            Hsla,
            Option<Div>,
            Option<Button>,
        ) = match ai.state {
            AiState::Ready => (
                MarkKind::Check,
                "Connected and ready.".to_string(),
                colors.ink,
                None,
                Some(self.check_again(true, cx)),
            ),
            AiState::NotSignedIn => {
                let sign_in = ai.sign_in.as_deref().filter(|line| !line.trim().is_empty());
                let help = match sign_in {
                    Some(line) => self.help(
                        "Open the Terminal app, type the line below and press Return. Then follow what it says.",
                        Some(line),
                        cx,
                    ),
                    None => self.help(
                        &format!("Sign in to {name} on this computer."),
                        None,
                        cx,
                    ),
                };
                (
                    MarkKind::Look,
                    "Not signed in.".to_string(),
                    colors.amber,
                    Some(help),
                    Some(self.check_again(false, cx)),
                )
            }
            AiState::NotInstalled | AiState::Unknown => (
                MarkKind::Look,
                format!("Blank could not tell whether {name} is ready."),
                colors.amber,
                None,
                Some(self.check_again(false, cx)),
            ),
        };

        let mut line1 = div()
            .flex()
            .items_baseline()
            .gap(px(8.0))
            .overflow_hidden()
            .child(
                div()
                    .flex_none()
                    .whitespace_nowrap()
                    .text_strong()
                    .text_color(colors.ink)
                    .child(ai.name.clone()),
            );
        if let Some(version) = version {
            line1 = line1.child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_meta()
                    .text_color(colors.ink_3)
                    .child(format!("Version {version}")),
            );
        }

        let mut text = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .child(line1)
            .child(div().text_body().text_color(line_colour).child(line));
        if let Some(help) = help {
            text = text.child(help);
        }

        let mut row = base()
            .child(
                div()
                    .flex_none()
                    .self_start()
                    .mt(px(4.0))
                    .child(Mark::new(kind)),
            )
            .child(text);
        if let Some(button) = button {
            row = row.child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_end()
                    .min_w(px(104.0))
                    .self_start()
                    .mt(px(4.0))
                    .child(button),
            );
        }
        row
    }
}

impl Render for SettingsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;

        let back = div().flex().flex_none().pt(px(16.0)).px(px(24.0)).child(
            BackLink::new("settings-back", self.back.clone())
                .on_click(cx.listener(|_, _, _, cx| cx.emit(SettingsEvent::Back))),
        );
        let head = div()
            .flex()
            .flex_col()
            .flex_none()
            .pt(px(6.0))
            .px(px(24.0))
            .pb(px(16.0))
            .child(
                div()
                    .text_title()
                    .text_color(colors.ink)
                    .truncate()
                    .child("Settings"),
            );
        let body = div()
            .id("settings-body")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_baseline()
                    .pt(px(16.0))
                    .px(px(24.0))
                    .pb(px(8.0))
                    .border_t_1()
                    .border_color(colors.hairline)
                    .child(div().text_strong().text_color(colors.ink).child("Your AI")),
            )
            .child(self.row(cx));

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(back)
            .child(head)
            .child(body)
    }
}
