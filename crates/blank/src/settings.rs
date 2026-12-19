use blank_core::AiState;
use blank_theme::ActiveTheme;
use blank_ui::{BackLink, Button, Mark, MarkKind, TextStyles, WorkingRing, WorkingRingSize};
use gpui::{
    Context, Div, EventEmitter, Hsla, IntoElement, Render, ScrollHandle, SharedString, Window, div,
    prelude::*, px,
};

/// A part of setting the AI up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetupStep {
    /// Installing the AI's program.
    Installing,
    /// Signing in to the AI.
    SigningIn,
}

/// Why a part of setting the AI up did not get through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetupFailureReason {
    /// It could not be started.
    CouldNotStart,
    /// It failed.
    Failed,
    /// It took too long and was stopped.
    TookTooLong,
}

/// A part of setting the AI up that did not get through, and why.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SetupFailure {
    /// The part that did not get through.
    pub step: SetupStep,
    /// Why it did not get through.
    pub reason: SetupFailureReason,
}

/// What the Settings view tells the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingsEvent {
    /// The back link was clicked.
    Back,
    /// `Check again` was clicked.
    CheckAgain,
    /// `Open the setup page` was clicked. Carries the address.
    OpenSetupPage(String),
    /// `Set up` or `Sign in` was clicked.
    SetUp,
    /// `Cancel` was clicked.
    Cancel,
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
    /// Whether Blank can install this AI by itself.
    pub can_install: bool,
    /// Whether Blank can start this AI's sign-in by itself.
    pub can_sign_in: bool,
    /// The part of a set-up under way now, when one is.
    pub setup: Option<SetupStep>,
    /// The part of the last set-up that did not get through, when one did not.
    pub failure: Option<SetupFailure>,
    /// Whether an ask to start a set-up is under way.
    pub starting: bool,
    /// Whether an ask to stop a set-up is under way.
    pub cancelling: bool,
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
    /// The address of its setup page, when there is one.
    pub setup_url: Option<String>,
}

/// The setup address, only when it begins with `https://`. Anything else counts as none.
fn setup_address(address: Option<&str>) -> Option<&str> {
    address.filter(|raw| raw.starts_with("https://"))
}

/// The first line Settings shows for the AI standing in `state`.
pub(crate) fn state_line(name: &str, state: AiState) -> String {
    match state {
        AiState::Ready => "Connected and ready.".to_string(),
        AiState::NotSignedIn => "Not signed in.".to_string(),
        AiState::NotInstalled => "Not installed on this computer.".to_string(),
        AiState::Unknown => format!("Blank could not tell whether {name} is ready."),
    }
}

/// The line Settings shows when setting the AI up failed in `step` for `reason`.
pub(crate) fn failure_line(name: &str, step: SetupStep, reason: SetupFailureReason) -> String {
    match (step, reason) {
        (SetupStep::Installing, SetupFailureReason::CouldNotStart) => {
            "Blank could not start the installer.".to_string()
        }
        (SetupStep::Installing, SetupFailureReason::Failed) => {
            format!("Blank could not install {name}.")
        }
        (SetupStep::Installing, SetupFailureReason::TookTooLong) => {
            format!("Installing {name} took too long and was stopped.")
        }
        (SetupStep::SigningIn, SetupFailureReason::CouldNotStart) => {
            "Blank could not start the sign-in.".to_string()
        }
        (SetupStep::SigningIn, SetupFailureReason::Failed) => {
            "The sign-in did not finish.".to_string()
        }
        (SetupStep::SigningIn, SetupFailureReason::TookTooLong) => {
            "The sign-in took too long and was stopped.".to_string()
        }
    }
}

/// The mark at the left of the AI's row.
enum RowMark {
    /// One of the still shapes.
    Still(MarkKind),
    /// The turning ring that shows a set-up or a check under way.
    Working,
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
                can_install: false,
                can_sign_in: false,
                setup: None,
                failure: None,
                starting: false,
                cancelling: false,
            },
            scroll: ScrollHandle::new(),
        }
    }

    /// Shows freshly given values.
    pub fn show(&mut self, values: SettingsValues, cx: &mut Context<Self>) {
        self.values = values;
        cx.notify();
    }

    /// The values the view holds, as last shown.
    pub fn values(&self) -> &SettingsValues {
        &self.values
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

    /// The button that opens the AI's setup page.
    fn open_setup_page(&self, address: &str, cx: &mut Context<Self>) -> Button {
        let address = address.to_string();
        Button::new("settings-open-setup-page", "Open the setup page").on_click(
            cx.listener(move |_, _, _, cx| cx.emit(SettingsEvent::OpenSetupPage(address.clone()))),
        )
    }

    /// The `Set up` or `Sign in` button, whichever `label` names. It is the filled style. While
    /// an ask to start is under way it reads `Starting` and is disabled.
    fn set_up(&self, label: &'static str, cx: &mut Context<Self>) -> Button {
        Button::new(
            "settings-set-up",
            if self.values.starting {
                "Starting"
            } else {
                label
            },
        )
        .disabled(self.values.starting)
        .on_click(cx.listener(|_, _, _, cx| cx.emit(SettingsEvent::SetUp)))
    }

    /// The `Cancel` button, the quiet text style. While an ask to stop is under way it reads
    /// `Cancelling` and is disabled.
    fn cancel(&self, cx: &mut Context<Self>) -> Button {
        Button::new(
            "settings-cancel",
            if self.values.cancelling {
                "Cancelling"
            } else {
                "Cancel"
            },
        )
        .text()
        .disabled(self.values.cancelling)
        .on_click(cx.listener(|_, _, _, cx| cx.emit(SettingsEvent::Cancel)))
    }

    /// Help under the second line: a sentence, then a line to type in its own box when there is
    /// one, then a note when there is one.
    fn help(
        &self,
        sentence: &str,
        line: Option<&str>,
        note: Option<&str>,
        cx: &mut Context<Self>,
    ) -> Div {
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
        if let Some(note) = note {
            help = help.child(
                div()
                    .mt(px(8.0))
                    .text_meta()
                    .text_color(colors.ink_3)
                    .child(note.to_string()),
            );
        }
        help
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
            return base()
                .child(
                    div()
                        .flex_none()
                        .self_start()
                        .mt(px(4.0))
                        .child(WorkingRing::new(WorkingRingSize::Small)),
                )
                .child(
                    div()
                        .text_body()
                        .text_color(colors.ink_3)
                        .child("Checking your AI."),
                );
        };

        let name = ai.name.as_str();
        let known_version = ai.version.as_deref().filter(|version| !version.is_empty());
        let (kind, version, line, line_colour, help, button): (
            RowMark,
            Option<&str>,
            String,
            Hsla,
            Option<Div>,
            Option<Button>,
        ) = match self.values.setup {
            Some(SetupStep::Installing) => (
                RowMark::Working,
                known_version,
                format!("Installing {name}."),
                colors.ink,
                Some(self.help("This can take a few minutes.", None, None, cx)),
                Some(self.cancel(cx)),
            ),
            Some(SetupStep::SigningIn) => (
                RowMark::Working,
                known_version,
                "Waiting for you to sign in.".to_string(),
                colors.ink,
                Some(self.help(
                    &format!(
                        "Your browser has opened the sign-in page for {name}. Sign in there, then come back to this window."
                    ),
                    None,
                    Some("Blank never sees your password."),
                    cx,
                )),
                Some(self.cancel(cx)),
            ),
            None => match ai.state {
                AiState::Ready => (
                    RowMark::Still(MarkKind::Check),
                    known_version,
                    state_line(name, AiState::Ready),
                    colors.ink,
                    None,
                    Some(self.check_again(true, cx)),
                ),
                AiState::NotSignedIn => {
                    let sign_in = ai.sign_in.as_deref().filter(|line| !line.trim().is_empty());
                    if self.values.can_sign_in {
                        let sign_in_failure = self
                            .values
                            .failure
                            .filter(|failure| failure.step == SetupStep::SigningIn);
                        if let Some(failure) = sign_in_failure {
                            let line =
                                failure_line(name, SetupStep::SigningIn, failure.reason);
                            let help = match sign_in {
                                Some(sign_in) => self.help(
                                    "Try again. If it keeps happening, open the Terminal app, type the line below and press Return.",
                                    Some(sign_in),
                                    None,
                                    cx,
                                ),
                                None => {
                                    self.help("Try again in a moment.", None, None, cx)
                                }
                            };
                            (
                                RowMark::Still(MarkKind::Look),
                                known_version,
                                line,
                                colors.amber,
                                Some(help),
                                Some(self.set_up("Sign in", cx)),
                            )
                        } else {
                            let help = self.help(
                                &format!(
                                    "Blank opens the sign-in page for {name} in your browser. Sign in there to connect it."
                                ),
                                None,
                                Some("Blank never sees your password."),
                                cx,
                            );
                            (
                                RowMark::Still(MarkKind::Look),
                                known_version,
                                state_line(name, AiState::NotSignedIn),
                                colors.amber,
                                Some(help),
                                Some(self.set_up("Sign in", cx)),
                            )
                        }
                    } else {
                        let help = match sign_in {
                            Some(line) => self.help(
                                "Open the Terminal app, type the line below and press Return. Then follow what it says.",
                                Some(line),
                                Some("Blank checks again when you come back to this window."),
                                cx,
                            ),
                            None => self.help(
                                &format!("Sign in to {name} on this computer."),
                                None,
                                Some("Blank checks again when you come back to this window."),
                                cx,
                            ),
                        };
                        (
                            RowMark::Still(MarkKind::Look),
                            known_version,
                            state_line(name, AiState::NotSignedIn),
                            colors.amber,
                            Some(help),
                            Some(self.check_again(false, cx)),
                        )
                    }
                }
                AiState::NotInstalled => {
                    if self.values.can_install {
                        let install_failure = self
                            .values
                            .failure
                            .filter(|failure| failure.step == SetupStep::Installing);
                        if let Some(failure) = install_failure {
                            let line =
                                failure_line(name, SetupStep::Installing, failure.reason);
                            let help = self.help(
                                "Check your internet connection and try again.",
                                None,
                                None,
                                cx,
                            );
                            (
                                RowMark::Still(MarkKind::Look),
                                None,
                                line,
                                colors.amber,
                                Some(help),
                                Some(self.set_up("Set up", cx)),
                            )
                        } else {
                            let help = self.help(
                                &format!(
                                    "Blank can install {name} for you. Then your browser opens so you can sign in."
                                ),
                                None,
                                None,
                                cx,
                            );
                            (
                                RowMark::Still(MarkKind::Look),
                                None,
                                state_line(name, AiState::NotInstalled),
                                colors.amber,
                                Some(help),
                                Some(self.set_up("Set up", cx)),
                            )
                        }
                    } else {
                        let address = setup_address(ai.setup_url.as_deref());
                        let (help, button) = match address {
                            Some(address) => (
                                self.help(
                                    &format!(
                                        "{name} is a program that runs in the terminal. Its setup page shows how to install it."
                                    ),
                                    None,
                                    Some("Blank checks again when you come back to this window."),
                                    cx,
                                ),
                                self.open_setup_page(address, cx),
                            ),
                            None => (
                                self.help(
                                    &format!("Install {name} on this computer."),
                                    None,
                                    Some("Blank checks again when you come back to this window."),
                                    cx,
                                ),
                                self.check_again(false, cx),
                            ),
                        };
                        (
                            RowMark::Still(MarkKind::Look),
                            None,
                            state_line(name, AiState::NotInstalled),
                            colors.amber,
                            Some(help),
                            Some(button),
                        )
                    }
                }
                AiState::Unknown => (
                    RowMark::Still(MarkKind::Look),
                    known_version,
                    state_line(name, AiState::Unknown),
                    colors.amber,
                    None,
                    Some(self.check_again(false, cx)),
                ),
            },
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

        let mark = match kind {
            RowMark::Still(kind) => Mark::new(kind).into_any_element(),
            RowMark::Working => WorkingRing::new(WorkingRingSize::Small).into_any_element(),
        };
        let mut row = base()
            .child(div().flex_none().self_start().mt(px(4.0)).child(mark))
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

#[cfg(test)]
mod tests {
    use super::setup_address;

    #[test]
    fn only_an_https_address_counts_as_one() {
        assert_eq!(
            setup_address(Some("https://code.claude.com/docs/en/setup")),
            Some("https://code.claude.com/docs/en/setup")
        );
        assert_eq!(setup_address(Some("http://example.com/setup")), None);
        assert_eq!(setup_address(Some("code.claude.com")), None);
        assert_eq!(setup_address(Some("")), None);
        assert_eq!(setup_address(None), None);
    }
}
