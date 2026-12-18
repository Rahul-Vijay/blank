use blank_core::{APP_ID, APP_NAME, APP_VERSION, Workspace, WorkspaceSession};
use blank_theme::ActiveTheme;
use blank_ui::{Button, TextStyles, TopBar, TopBarMark, UI_FONT, ui_font_features};
use gpui::{
    App, Bounds, Context, FocusHandle, Focusable, Global, Menu, MenuItem, SystemMenuType,
    TitlebarOptions, Window, WindowBounds, WindowOptions, div, point, prelude::*, px, size,
};

use crate::actions::{CloseWindow, NewWindow, Quit};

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
    _session: WorkspaceSession,
    workspace: Workspace,
    focus_handle: FocusHandle,
}

impl BlankWindow {
    pub fn new(
        session: WorkspaceSession,
        workspace: Workspace,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            _session: session,
            workspace,
            focus_handle: cx.focus_handle(),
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
        let colors = cx.theme().colors;

        let today = TopBarMark::new("top-bar-today", "Today").active(true);
        let today = if self.workspace.waiting > 0 {
            today
                .count(self.workspace.waiting.to_string())
                .pencil_count()
        } else {
            today
        };
        let mut top_bar = TopBar::new().mark(today);
        for list in &self.workspace.lists {
            top_bar = top_bar.mark(
                TopBarMark::new(list.id.clone(), list.name.clone()).count(list.count.to_string()),
            );
        }

        div()
            .id("blank-window")
            .key_context("BlankWindow")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::close_window))
            .flex()
            .flex_col()
            .size_full()
            .bg(colors.window)
            .text_color(colors.ink)
            .font_family(UI_FONT)
            .text_size(px(14.0))
            .line_height(px(20.0))
            .font_features(ui_font_features())
            .child(top_bar)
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
                            .bg(colors.window)
                            .border_1()
                            .border_color(colors.hairline)
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div().text_title().text_color(colors.ink).child(APP_NAME),
                                    )
                                    .child(
                                        div()
                                            .px_2()
                                            .py(px(2.0))
                                            .rounded_md()
                                            .bg(colors.raised)
                                            .border_1()
                                            .border_color(colors.hairline_strong)
                                            .text_meta()
                                            .text_color(colors.ink_3)
                                            .child(format!("v{APP_VERSION}")),
                                    ),
                            )
                            .child(
                                div()
                                    .text_body()
                                    .text_color(colors.ink_3)
                                    .text_center()
                                    .child(
                                        "A blank GPUI canvas ready for what you're building next.",
                                    ),
                            )
                            .child(
                                div().flex().items_center().gap_2().pt_2().child(
                                    Button::new("new-window-btn", "New Window")
                                        .on_click(|_, _, cx| open_blank_window(cx)),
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
            traffic_light_position: Some(point(px(16.0), px(14.0))),
        }),
        window_min_size: Some(size(px(MIN_WINDOW_WIDTH), px(MIN_WINDOW_HEIGHT))),
        app_id: Some(APP_ID.to_string()),
        ..Default::default()
    };

    cx.open_window(options, move |window, cx| {
        let view = cx.new(|cx| BlankWindow::new(session, Workspace::default(), window, cx));
        view.focus_handle(cx).focus(window, cx);
        view
    })
    .detach_and_log_err(cx);
}
