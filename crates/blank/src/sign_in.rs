//! The sign-in screen shown in place of the whole window while nobody is signed in.

use blank_theme::{ActiveTheme, ThemeColors};
use blank_ui::{Button, TextStyles};
use gpui::{Context, Div, EventEmitter, IntoElement, Render, Window, div, prelude::*, px};

/// What the sign-in view shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SignInScreen {
    /// Ask the person to sign in.
    SignIn,
}

/// What the sign-in view tells the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignInEvent {
    /// `Sign in` was clicked.
    SignIn,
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
            screen: SignInScreen::SignIn,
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
    fn sign_in(&self, cx: &mut Context<Self>) -> Div {
        let colors = cx.theme().colors;
        let button = Button::new("sign-in", "Sign in")
            .on_click(cx.listener(|_, _, _, cx| cx.emit(SignInEvent::SignIn)));
        column()
            .child(title("Sign in to Blank", colors))
            .child(sub(
                "Your browser opens for this. Come back here when you are done.",
                colors,
            ))
            .child(div().mt(px(22.0)).child(button))
    }
}

impl Render for SignInView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = match &self.screen {
            SignInScreen::SignIn => self.sign_in(cx),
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
