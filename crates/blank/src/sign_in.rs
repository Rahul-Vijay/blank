//! The sign-in screen shown in place of the whole window while nobody is signed in.

use std::fmt;

use blank_protocol::SignInFailure;
use blank_theme::{ActiveTheme, ThemeColors};
use blank_ui::{Button, Logo, TextStyles, WorkingRing, WorkingRingSize};
use gpui::{Context, Div, EventEmitter, IntoElement, Render, Window, div, prelude::*, px};

/// Why the last sign-in attempt did not get through, as the sign-in screen says it. It
/// has no `Debug` that prints its words, so that another account's email is never printed
/// by accident.
#[derive(Clone, PartialEq, Eq)]
pub enum SignInProblem {
    /// The sign-in service could not be reached.
    Unreachable,
    /// The service refused the code, the wait was given up, or it took too long.
    DidNotFinish,
    /// The workspace belongs to another account.
    OtherOwner {
        /// That account's email, when known.
        email: Option<String>,
    },
    /// Blank could not open the person's browser.
    Browser,
}

impl fmt::Debug for SignInProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SignInProblem::Unreachable => f.write_str("SignInProblem::Unreachable"),
            SignInProblem::DidNotFinish => f.write_str("SignInProblem::DidNotFinish"),
            SignInProblem::OtherOwner { .. } => f.write_str("SignInProblem::OtherOwner"),
            SignInProblem::Browser => f.write_str("SignInProblem::Browser"),
        }
    }
}

impl SignInProblem {
    /// The problem a failed attempt's standing names.
    pub fn from_failure(failure: &SignInFailure) -> SignInProblem {
        match failure {
            SignInFailure::Unreachable => SignInProblem::Unreachable,
            SignInFailure::Refused => SignInProblem::DidNotFinish,
            SignInFailure::OtherOwner { email } => SignInProblem::OtherOwner {
                email: email.clone(),
            },
        }
    }

    /// The line the sign-in screen shows above its button.
    pub fn line(&self) -> String {
        match self {
            SignInProblem::Unreachable => {
                "Blank could not reach the sign-in service. Check your internet connection and try again."
                    .to_string()
            }
            SignInProblem::DidNotFinish => "Signing in did not finish. Try again.".to_string(),
            SignInProblem::OtherOwner { email: Some(email) } => {
                format!("This workspace belongs to {email}. Sign in with that account.")
            }
            SignInProblem::OtherOwner { email: None } => {
                "This workspace belongs to another account. Sign in with that account."
                    .to_string()
            }
            SignInProblem::Browser => "Blank could not open your browser. Try again.".to_string(),
        }
    }
}

/// What the sign-in view shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SignInScreen {
    /// Ask the person to sign in, with one line above the button when an attempt failed.
    SignIn {
        /// The problem shown above the button, when one is.
        problem: Option<SignInProblem>,
    },
    /// Wait for the person to finish signing in in their browser.
    Waiting,
}

/// What the sign-in view tells the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignInEvent {
    /// `Sign in` was clicked.
    SignIn,
    /// `Open the browser again` was clicked.
    OpenBrowserAgain,
    /// `Cancel` was clicked.
    Cancel,
}

/// The screen shown before anything else while nobody is signed in.
pub struct SignInView {
    screen: SignInScreen,
}

impl EventEmitter<SignInEvent> for SignInView {}

impl Default for SignInView {
    fn default() -> Self {
        Self::new()
    }
}

impl SignInView {
    /// A sign-in view that asks the person to sign in.
    pub fn new() -> Self {
        Self {
            screen: SignInScreen::SignIn { problem: None },
        }
    }

    /// Shows `screen`.
    pub fn show(&mut self, screen: SignInScreen, cx: &mut Context<Self>) {
        self.screen = screen;
        cx.notify();
    }

    /// The screen the view holds, as last shown.
    pub fn screen(&self) -> &SignInScreen {
        &self.screen
    }

    /// The screen asking the person to sign in.
    fn sign_in(&self, problem: &Option<SignInProblem>, cx: &mut Context<Self>) -> Div {
        let colors = cx.theme().colors;
        let button = Button::new("sign-in", "Sign in")
            .on_click(cx.listener(|_, _, _, cx| cx.emit(SignInEvent::SignIn)));
        let mut page = column().child(title_with_logo(colors)).child(sub(
            "Your browser opens for this. Come back here when you are done.",
            colors,
        ));
        if let Some(problem) = problem {
            page = page.child(sentence(&problem.line(), colors));
        }
        page.child(div().mt(px(22.0)).child(button))
    }

    /// The screen waiting for the person to finish in their browser.
    fn waiting(&self, cx: &mut Context<Self>) -> Div {
        let colors = cx.theme().colors;
        let open_again = Button::new("sign-in-open-browser", "Open the browser again")
            .on_click(cx.listener(|_, _, _, cx| cx.emit(SignInEvent::OpenBrowserAgain)));
        let cancel = Button::new("sign-in-cancel", "Cancel")
            .quiet()
            .on_click(cx.listener(|_, _, _, cx| cx.emit(SignInEvent::Cancel)));
        column()
            .child(logo())
            .child(title("Waiting for your browser", colors))
            .child(
                div()
                    .mt(px(6.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(8.0))
                    .child(WorkingRing::new(WorkingRingSize::Small))
                    .child(
                        div()
                            .text_body()
                            .text_color(colors.soft)
                            .child("Finish signing in there. This window continues by itself."),
                    ),
            )
            .child(div().mt(px(22.0)).child(open_again))
            .child(div().mt(px(16.0)).child(cancel))
    }
}

impl Render for SignInView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = match &self.screen {
            SignInScreen::SignIn { problem } => self.sign_in(problem, cx),
            SignInScreen::Waiting => self.waiting(cx),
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

/// Blank's lockup centred above the heading, 32 px above it.
fn logo() -> Div {
    div().mb(px(32.0)).child(Logo::new())
}

/// The sign-in title: the words "Sign in to" with Blank's lockup as the last word.
fn title_with_logo(colors: ThemeColors) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(10.0))
        .child(title("Sign in to", colors))
        .child(Logo::new().height(24.0))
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
        .text_color(colors.soft)
        .text_center()
        .child(text.to_string())
}

/// A sentence under the sub line, at most 416 px wide and wrapped.
fn sentence(text: &str, colors: ThemeColors) -> Div {
    div()
        .mt(px(22.0))
        .max_w(px(416.0))
        .text_body()
        .text_color(colors.bad)
        .text_center()
        .child(text.to_string())
}

#[cfg(test)]
mod tests {
    use super::SignInProblem;

    #[test]
    fn every_problem_has_its_plain_line() {
        let cases = [
            (
                SignInProblem::Unreachable,
                "Blank could not reach the sign-in service. Check your internet connection and try again.",
            ),
            (
                SignInProblem::DidNotFinish,
                "Signing in did not finish. Try again.",
            ),
            (
                SignInProblem::OtherOwner {
                    email: Some("owner@example.com".to_string()),
                },
                "This workspace belongs to owner@example.com. Sign in with that account.",
            ),
            (
                SignInProblem::OtherOwner { email: None },
                "This workspace belongs to another account. Sign in with that account.",
            ),
            (
                SignInProblem::Browser,
                "Blank could not open your browser. Try again.",
            ),
        ];
        for (problem, line) in cases {
            assert_eq!(problem.line(), line);
        }
    }
}
