#[cfg(target_os = "macos")]
mod macos {
    use std::path::PathBuf;

    use anyhow::Result;
    use blank::app::BlankWindow;
    use blank::bar::Bar;
    use blank::today::Today;
    use blank_core::{ItemState, ListSummary, Place, TodayItem, Workspace};
    use blank_theme::{ActiveTheme, Theme, ThemeMode};
    use blank_ui::{Button, TextInput, UI_FONT, field_box, ui_font_features};
    use gpui::{
        AnyView, App, AppContext, Context, Entity, Focusable, IntoElement, Modifiers, Render,
        VisualTestAppContext, Window, div, point, prelude::*, px, size,
    };

    struct Scene {
        name: &'static str,
        size: (f32, f32),
        build: fn(&mut Window, &mut App) -> AnyView,
        hover: Option<(f32, f32)>,
    }

    struct SceneView(AnyView);

    impl Render for SceneView {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            self.0.clone()
        }
    }

    fn sample_workspace() -> Workspace {
        Workspace {
            lists: vec![
                ListSummary {
                    id: "leads".to_string(),
                    name: "Leads".to_string(),
                    count: 84,
                },
                ListSummary {
                    id: "jobs".to_string(),
                    name: "Jobs".to_string(),
                    count: 41,
                },
                ListSummary {
                    id: "invoices".to_string(),
                    name: "Invoices".to_string(),
                    count: 63,
                },
            ],
        }
    }

    fn sample_today() -> Vec<TodayItem> {
        vec![
            TodayItem {
                id: 1,
                state: ItemState::Waiting,
                name: "Crestline Roof".to_string(),
                meta: "Quote signed, 9:12 am".to_string(),
                plan: "Start the job on Jan 1 with Sarah. Send invoice 1052.".to_string(),
                done: Some("Job starts Jan 1 with Sarah. Invoice 1052 sent.".to_string()),
                amount: Some("$6,500".to_string()),
                count: None,
                approved: None,
                proof: None,
            },
            TodayItem {
                id: 2,
                state: ItemState::Waiting,
                name: "Harbor Plumbing".to_string(),
                meta: "Deposit received, 8:44 am".to_string(),
                plan: "Mark the $2,000 deposit as paid. Open the Q1 pipe inspection for Dev."
                    .to_string(),
                done: Some(
                    "$2,000 deposit marked paid. Q1 pipe inspection opened for Dev.".to_string(),
                ),
                amount: Some("$2,000".to_string()),
                count: None,
                approved: None,
                proof: None,
            },
            TodayItem {
                id: 3,
                state: ItemState::Held,
                name: "Northstar Co.".to_string(),
                meta: "Reminder held until Dec 20".to_string(),
                plan: "Mike said their accounts payable run clears on Dec 19.".to_string(),
                done: None,
                amount: Some("$8,400".to_string()),
                count: None,
                approved: None,
                proof: None,
            },
            TodayItem {
                id: 4,
                state: ItemState::Waiting,
                name: "14 routine invoices".to_string(),
                meta: "0 anomalies".to_string(),
                plan: "Each one matches a finished job. Open to check any of them.".to_string(),
                done: Some("All 14 sent.".to_string()),
                amount: Some("$28,400".to_string()),
                count: Some(14),
                approved: None,
                proof: None,
            },
            TodayItem {
                id: 5,
                state: ItemState::Waiting,
                name: "New rule".to_string(),
                meta: "You described it at 8:30 am".to_string(),
                plan: "Take a 40% deposit on commercial jobs over $15,000. Tested on a sample job: $18,000 total, $7,200 deposit.".to_string(),
                done: Some("Commercial jobs over $15,000 now take a 40% deposit.".to_string()),
                amount: None,
                count: None,
                approved: None,
                proof: None,
            },
            TodayItem {
                id: 6,
                state: ItemState::Approved,
                name: "Bayside Freight".to_string(),
                meta: "Invoice paid, 8:01 am".to_string(),
                plan: "Mark invoice 1038 as paid.".to_string(),
                done: Some("Invoice 1038 marked paid.".to_string()),
                amount: Some("$6,100".to_string()),
                count: None,
                approved: Some("8:05 am".to_string()),
                proof: None,
            },
        ]
    }

    fn blank_window(window: &mut Window, cx: &mut App) -> AnyView {
        cx.new(|cx| BlankWindow::new(sample_workspace(), sample_today(), window, cx))
            .into()
    }

    fn blank_window_list(window: &mut Window, cx: &mut App) -> AnyView {
        let view = cx.new(|cx| BlankWindow::new(sample_workspace(), sample_today(), window, cx));
        view.update(cx, |view, cx| {
            view.go_to(Place::List("leads".to_string()), cx);
        });
        view.into()
    }

    fn blank_window_empty(window: &mut Window, cx: &mut App) -> AnyView {
        cx.new(|cx| BlankWindow::new(Workspace::default(), Vec::new(), window, cx))
            .into()
    }

    fn blank_window_approved(window: &mut Window, cx: &mut App) -> AnyView {
        let view = cx.new(|cx| BlankWindow::new(sample_workspace(), sample_today(), window, cx));
        view.update(cx, |view, cx| {
            view.today().clone().update(cx, |today, cx| {
                today.approve(1, cx);
                today.approve(4, cx);
            });
        });
        view.into()
    }

    struct TodayStates {
        today: Entity<Today>,
    }

    impl Render for TodayStates {
        fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let colors = cx.theme().colors;

            div()
                .size_full()
                .bg(colors.window)
                .text_color(colors.ink)
                .font_family(UI_FONT)
                .text_size(px(14.0))
                .line_height(px(20.0))
                .font_features(ui_font_features())
                .flex()
                .flex_col()
                .child(self.today.clone())
        }
    }

    fn today_states(_window: &mut Window, cx: &mut App) -> AnyView {
        let today = cx.new(|_| {
            Today::new(vec![
                TodayItem {
                    id: 1,
                    state: ItemState::Waiting,
                    name: "Crestline Roof".to_string(),
                    meta: "Quote signed, 9:12 am".to_string(),
                    plan: "Start the job on Jan 1 with Sarah. Send invoice 1052.".to_string(),
                    done: None,
                    amount: Some("$6,500".to_string()),
                    count: None,
                    approved: None,
                    proof: None,
                },
                TodayItem {
                    id: 2,
                    state: ItemState::NeedsLook,
                    name: "Kestrel Foods".to_string(),
                    meta: "Invoice 1049".to_string(),
                    plan: "Billed for 14 hours. The job log shows 11.".to_string(),
                    done: None,
                    amount: Some("$1,540".to_string()),
                    count: None,
                    approved: None,
                    proof: None,
                },
                TodayItem {
                    id: 3,
                    state: ItemState::Held,
                    name: "Northstar Co.".to_string(),
                    meta: "Reminder held until Dec 20".to_string(),
                    plan: "Mike said their accounts payable run clears on Dec 19.".to_string(),
                    done: None,
                    amount: Some("$8,400".to_string()),
                    count: None,
                    approved: None,
                    proof: None,
                },
                TodayItem {
                    id: 4,
                    state: ItemState::Approved,
                    name: "Bayside Freight".to_string(),
                    meta: "Invoice paid, 8:01 am".to_string(),
                    plan: "Mark invoice 1038 as paid.".to_string(),
                    done: Some("Invoice 1038 marked paid.".to_string()),
                    amount: Some("$6,100".to_string()),
                    count: None,
                    approved: Some("9:20 am".to_string()),
                    proof: None,
                },
                TodayItem {
                    id: 5,
                    state: ItemState::Failed,
                    name: "New rule".to_string(),
                    meta: "You described it at 10:02 am".to_string(),
                    plan: "The test failed on a job with no customer. Nothing was changed."
                        .to_string(),
                    done: None,
                    amount: None,
                    count: None,
                    approved: None,
                    proof: None,
                },
                TodayItem {
                    id: 6,
                    state: ItemState::Waiting,
                    name: "14 routine invoices".to_string(),
                    meta: "0 anomalies".to_string(),
                    plan: "Each one matches a finished job. Open to check any of them.".to_string(),
                    done: Some("All 14 sent.".to_string()),
                    amount: Some("$28,400".to_string()),
                    count: Some(14),
                    approved: None,
                    proof: None,
                },
            ])
        });

        cx.new(|_| TodayStates { today }).into()
    }

    struct ButtonsGallery;

    impl Render for ButtonsGallery {
        fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let colors = cx.theme().colors;

            div()
                .size_full()
                .bg(colors.window)
                .text_color(colors.ink)
                .font_family(UI_FONT)
                .text_size(px(14.0))
                .line_height(px(20.0))
                .font_features(ui_font_features())
                .p(px(24.0))
                .flex()
                .flex_col()
                .gap(px(16.0))
                .child(div().flex().child(Button::new("b1", "Approve")))
                .child(
                    div()
                        .flex()
                        .child(Button::new("b2", "Approve").disabled(true)),
                )
                .child(div().flex().child(Button::new("b3", "Undo").text()))
                .child(
                    div()
                        .flex()
                        .child(Button::new("b4", "Undo").text().disabled(true)),
                )
        }
    }

    fn buttons_gallery(_window: &mut Window, cx: &mut App) -> AnyView {
        cx.new(|_| ButtonsGallery).into()
    }

    struct FieldGallery {
        placeholder: Entity<TextInput>,
        focused: Entity<TextInput>,
        long: Entity<TextInput>,
        selected: Entity<TextInput>,
    }

    impl Render for FieldGallery {
        fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let colors = cx.theme().colors;

            div()
                .size_full()
                .bg(colors.window)
                .text_color(colors.ink)
                .font_family(UI_FONT)
                .text_size(px(14.0))
                .line_height(px(20.0))
                .font_features(ui_font_features())
                .p(px(24.0))
                .flex()
                .flex_col()
                .gap(px(16.0))
                .child(field_box(cx).child(self.placeholder.clone()))
                .child(
                    field_box(cx)
                        .border_color(colors.ink_3)
                        .child(self.focused.clone()),
                )
                .child(field_box(cx).child(self.long.clone()))
                .child(field_box(cx).child(self.selected.clone()))
        }
    }

    const LONG_SENTENCE: &str = "The invoices from last month were sent on the first working day, and every one of them was paid within thirty days except two that were paid a week late after we sent a reminder with the updated bank details and a copy of the statement.";

    fn field_gallery(window: &mut Window, cx: &mut App) -> AnyView {
        let placeholder = cx.new(|cx| {
            TextInput::new(cx)
                .with_placeholder("Type what you want changed, or paste an email, a note or a CSV")
        });
        let focused = cx.new(TextInput::new);
        focused.update(cx, |field, cx| {
            field.set_text("Change payment terms to net 30", cx)
        });
        focused.focus_handle(cx).focus(window, cx);
        let long = cx.new(TextInput::new);
        long.update(cx, |field, cx| field.set_text(LONG_SENTENCE, cx));
        let selected = cx.new(TextInput::new);
        selected.update(cx, |field, cx| {
            field.set_text("Change payment terms to net 30", cx)
        });
        selected.update(cx, |field, cx| field.select_all(cx));

        cx.new(|_| FieldGallery {
            placeholder,
            focused,
            long,
            selected,
        })
        .into()
    }

    struct BarGallery {
        resting: Entity<Bar>,
        typing: Entity<Bar>,
        working: Entity<Bar>,
        done: Entity<Bar>,
    }

    impl Render for BarGallery {
        fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let colors = cx.theme().colors;

            div()
                .size_full()
                .bg(colors.window)
                .text_color(colors.ink)
                .font_family(UI_FONT)
                .text_size(px(14.0))
                .line_height(px(20.0))
                .font_features(ui_font_features())
                .flex()
                .flex_col()
                .child(self.resting.clone())
                .child(self.typing.clone())
                .child(self.working.clone())
                .child(self.done.clone())
        }
    }

    fn bar_gallery(window: &mut Window, cx: &mut App) -> AnyView {
        let resting = cx.new(Bar::new);
        let typing = cx.new(Bar::new);
        typing.update(cx, |bar, cx| bar.set_text("signed over $5,000", cx));
        let working = cx.new(Bar::new);
        working.update(cx, |bar, cx| {
            bar.set_text("signed over $5,000", cx);
            bar.set_working("Reading 84 leads", window, cx);
        });
        let done = cx.new(Bar::new);
        done.update(cx, |bar, cx| {
            bar.set_done("Showing 3 of 84 leads: signed, over $5,000", window, cx);
        });
        typing.update(cx, |bar, cx| bar.focus_field(window, cx));

        cx.new(|_| BarGallery {
            resting,
            typing,
            working,
            done,
        })
        .into()
    }

    fn scenes() -> Vec<Scene> {
        vec![
            Scene {
                name: "window",
                size: (1440.0, 900.0),
                build: blank_window,
                hover: Some((200.0, 22.0)),
            },
            Scene {
                name: "window-small",
                size: (640.0, 420.0),
                build: blank_window,
                hover: None,
            },
            Scene {
                name: "window-list",
                size: (1440.0, 900.0),
                build: blank_window_list,
                hover: None,
            },
            Scene {
                name: "window-empty",
                size: (1440.0, 900.0),
                build: blank_window_empty,
                hover: None,
            },
            Scene {
                name: "window-approved",
                size: (1440.0, 900.0),
                build: blank_window_approved,
                hover: None,
            },
            Scene {
                name: "today-states",
                size: (960.0, 414.0),
                build: today_states,
                hover: None,
            },
            Scene {
                name: "buttons",
                size: (480.0, 240.0),
                build: buttons_gallery,
                hover: Some((34.0, 130.0)),
            },
            Scene {
                name: "field",
                size: (560.0, 300.0),
                build: field_gallery,
                hover: None,
            },
            Scene {
                name: "bar",
                size: (720.0, 224.0),
                build: bar_gallery,
                hover: None,
            },
        ]
    }

    pub fn run(output_dir: PathBuf) -> Result<()> {
        std::fs::create_dir_all(&output_dir)?;

        let mut cx = VisualTestAppContext::new(gpui_platform::current_platform(false));
        cx.update(|cx| {
            blank_ui::load_fonts(cx)?;
            Ok::<(), anyhow::Error>(())
        })?;

        let palettes = [("light", ThemeMode::Light), ("dark", ThemeMode::Dark)];

        for (palette_name, mode) in palettes {
            cx.update(|cx| cx.set_global(Theme::for_mode(mode)));

            for scene in scenes() {
                let (width, height) = scene.size;
                let window =
                    cx.open_offscreen_window(size(px(width), px(height)), |window, cx| {
                        let root = (scene.build)(window, cx);
                        cx.new(|_| SceneView(root))
                    })?;
                cx.run_until_parked();

                let image = cx.capture_screenshot(window.into())?;
                let path = output_dir.join(format!("{}-{}.png", scene.name, palette_name));
                image.save(&path)?;
                println!("{} {}x{}", path.display(), image.width(), image.height());

                if let Some((x, y)) = scene.hover {
                    cx.simulate_mouse_move(
                        window.into(),
                        point(px(x), px(y)),
                        None,
                        Modifiers::default(),
                    );
                    cx.run_until_parked();
                    let image = cx.capture_screenshot(window.into())?;
                    let path =
                        output_dir.join(format!("{}-hover-{}.png", scene.name, palette_name));
                    image.save(&path)?;
                    println!("{} {}x{}", path.display(), image.width(), image.height());
                }

                cx.update_window(window.into(), |_, window, _| window.remove_window())?;
            }
        }

        Ok(())
    }
}

fn main() {
    #[cfg(target_os = "macos")]
    {
        let output_dir = std::env::args()
            .nth(1)
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from("target/shots"));

        if let Err(error) = macos::run(output_dir) {
            eprintln!("blank-shots failed: {error:#}");
            std::process::exit(1);
        }
    }

    #[cfg(not(target_os = "macos"))]
    {
        eprintln!("blank-shots works on macOS only");
        std::process::exit(1);
    }
}
