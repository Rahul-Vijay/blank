use blank_core::{APP_ID, APP_NAME, APP_VERSION, WorkspaceSession};
use blank_theme::{ActiveTheme, Theme};
use blank_ui::{Button, TitleBar};
use gpui::{
    App, Bounds, Context, FocusHandle, Focusable, FontWeight, Global, Menu, MenuItem, Subscription,
    SystemMenuType, TitlebarOptions, Window, WindowBounds, WindowOptions, div, point, prelude::*,
    px, size,
};

use crate::actions::{CloseWindow, NewWindow, Quit, ToggleTheme};

const DEFAULT_WINDOW_WIDTH: f32 = 1440.0;
const DEFAULT_WINDOW_HEIGHT: f32 = 900.0;
const MIN_WINDOW_WIDTH: f32 = 640.0;
const MIN_WINDOW_HEIGHT: f32 = 420.0;
const WINDOW_CASCADE_STEP: f32 = 28.0;

#[derive(Default)]
struct WindowCounter {
    next: usize,
}

impl Global for WindowCounter {}

impl WindowCounter {
    fn next_number(cx: &mut App) -> usize {
        if !cx.has_global::<Self>() {
            cx.set_global(Self { next: 0 });
        }
        let counter = cx.global_mut::<Self>();
        counter.next += 1;
        counter.next
    }
}

/// Root view for each `blank` application window.
pub struct BlankWindow {
    session: WorkspaceSession,
    focus_handle: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl BlankWindow {
    pub fn new(session: WorkspaceSession, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let appearance_subscription = cx.observe_window_appearance(window, |_this, window, cx| {
            Theme::sync_system_appearance(window.appearance(), cx);
        });

        Self {
            session,
            focus_handle: cx.focus_handle(),
            _subscriptions: vec![appearance_subscription],
        }
    }

    fn close_window(&mut self, _: &CloseWindow, window: &mut Window, _cx: &mut Context<Self>) {
        window.remove_window();
    }
}

impl Focusable for BlankWindow {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for BlankWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let colors = theme.colors;
        let next_mode_label = format!("{} mode", theme.mode.toggled().label());

        div()
            .id("blank-window")
            .key_context("BlankWindow")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::close_window))
            .flex()
            .flex_col()
            .size_full()
            .bg(colors.background)
            .text_color(colors.text)
            .child(
                TitleBar::new(self.session.window_title()).trailing(
                    Button::new("titlebar-toggle-theme", next_mode_label.clone())
                        .ghost()
                        .on_click(|_, _, cx| Theme::toggle(cx)),
                ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .p_8()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap_4()
                            .max_w(px(440.0))
                            .p_8()
                            .rounded_xl()
                            .bg(colors.surface)
                            .border_1()
                            .border_color(colors.border_subtle)
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_2xl()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(colors.text)
                                            .child(APP_NAME),
                                    )
                                    .child(
                                        div()
                                            .px_2()
                                            .py(px(2.0))
                                            .rounded_md()
                                            .bg(colors.surface_elevated)
                                            .border_1()
                                            .border_color(colors.border)
                                            .text_xs()
                                            .text_color(colors.text_muted)
                                            .child(format!("v{APP_VERSION}")),
                                    ),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(colors.text_muted)
                                    .text_center()
                                    .child(
                                        "A blank GPUI canvas ready for what you're building next.",
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .pt_2()
                                    .child(
                                        Button::new("new-window-btn", "New Window")
                                            .primary()
                                            .on_click(|_, _, cx| open_blank_window(cx)),
                                    )
                                    .child(
                                        Button::new("toggle-theme-btn", next_mode_label)
                                            .on_click(|_, _, cx| Theme::toggle(cx)),
                                    ),
                            ),
                    ),
            )
    }
}

/// Installs native OS application menus.
pub fn install_menus(cx: &mut App) {
    cx.set_menus([
        Menu::new(APP_NAME).items([
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action("Toggle Theme", ToggleTheme),
            MenuItem::separator(),
            MenuItem::action(format!("Quit {APP_NAME}"), Quit),
        ]),
        Menu::new("Window").items([
            MenuItem::action("New Window", NewWindow),
            MenuItem::action("Close Window", CloseWindow),
        ]),
    ]);
}

/// Opens a new `blank` window with centered bounds and native titlebar chrome.
pub fn open_blank_window(cx: &mut App) {
    let window_number = WindowCounter::next_number(cx);
    let session = WorkspaceSession::new(window_number);
    let title = session.window_title();

    let mut bounds = Bounds::centered(
        None,
        size(px(DEFAULT_WINDOW_WIDTH), px(DEFAULT_WINDOW_HEIGHT)),
        cx,
    );
    let cascade = px(WINDOW_CASCADE_STEP * ((window_number - 1) % 6) as f32);
    bounds.origin.x += cascade;
    bounds.origin.y += cascade;

    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(title.into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(12.0), px(12.0))),
        }),
        window_min_size: Some(size(px(MIN_WINDOW_WIDTH), px(MIN_WINDOW_HEIGHT))),
        app_id: Some(APP_ID.to_string()),
        ..Default::default()
    };

    cx.open_window(options, move |window, cx| {
        let view = cx.new(|cx| BlankWindow::new(session, window, cx));
        view.focus_handle(cx).focus(window, cx);
        view
    })
    .detach_and_log_err(cx);
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{TestAppContext, VisualTestContext};

    #[gpui::test]
    async fn opens_and_toggles_theme_via_action(cx: &mut TestAppContext) {
        cx.update(|cx| {
            Theme::init(cx);
            cx.on_action(|_: &ToggleTheme, cx| Theme::toggle(cx));
        });

        let initial_mode = cx.update(|cx| cx.theme().mode);

        let window = cx
            .update(|cx| {
                cx.open_window(Default::default(), |window, cx| {
                    cx.new(|cx| BlankWindow::new(WorkspaceSession::new(1), window, cx))
                })
            })
            .await
            .unwrap();

        let mut cx = VisualTestContext::from_window(window.into(), cx);
        let root = window.root(&mut cx).unwrap();
        let focus_handle = root.read_with(&cx, |view, _| view.focus_handle.clone());

        cx.update(|window, cx| {
            focus_handle.dispatch_action(&ToggleTheme, window, cx);
        });

        let toggled_mode = cx.update(|_, cx| cx.theme().mode);
        assert_eq!(toggled_mode, initial_mode.toggled());
    }
}
