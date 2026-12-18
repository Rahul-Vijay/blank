#[cfg(target_os = "macos")]
mod macos {
    use std::path::PathBuf;

    use anyhow::Result;
    use blank::app::BlankWindow;
    use blank_core::WorkspaceSession;
    use blank_theme::{Theme, ThemeMode};
    use gpui::{
        AnyView, App, AppContext, Context, IntoElement, Render, VisualTestAppContext, Window, px,
        size,
    };

    struct Scene {
        name: &'static str,
        size: (f32, f32),
        build: fn(&mut Window, &mut App) -> AnyView,
    }

    struct SceneView(AnyView);

    impl Render for SceneView {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            self.0.clone()
        }
    }

    fn blank_window(window: &mut Window, cx: &mut App) -> AnyView {
        let session = WorkspaceSession::new(1);
        cx.new(|cx| BlankWindow::new(session, window, cx)).into()
    }

    fn scenes() -> Vec<Scene> {
        vec![
            Scene {
                name: "window",
                size: (1440.0, 900.0),
                build: blank_window,
            },
            Scene {
                name: "window-small",
                size: (640.0, 420.0),
                build: blank_window,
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
