//! The Word editor program.

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

use blank_editor_host::{Editor, HostSink};
use blank_editor_wire::{FileKind, MCP_MODE};
use craft::ui::InstallSpec;
use craft::ui::shell::embed;
use craft::window::system::NoWindows;
use egui::Context;
use serde_json::json;
use wordcraft_doc::Document;
use wordcraft_engine::Session;
use wordcraft_ui_egui::{Services, WordApp, i18n::Lang, theme};

mod mcp;

static DARK: AtomicBool = AtomicBool::new(false);
static SETUP_ERROR: Mutex<Option<String>> = Mutex::new(None);

struct Word {
    app: WordApp,
}

impl Editor for Word {
    fn setup(ctx: &Context, dark: bool) {
        DARK.store(dark, Ordering::Relaxed);
        let spec = InstallSpec::new(
            craft::host::target::ShellInfo::default(),
            Arc::new(NoWindows),
        );
        if let Err(error) = embed::install(ctx, spec, &wordcraft_ui_egui::ui_fonts(Lang::EN)) {
            *SETUP_ERROR.lock().unwrap_or_else(|held| held.into_inner()) =
                Some(format!("the editor screen could not start: {error}"));
        }
    }

    fn open(_ctx: &Context, path: &str, _host: &HostSink) -> Result<Self, String> {
        if let Some(error) = SETUP_ERROR
            .lock()
            .unwrap_or_else(|held| held.into_inner())
            .take()
        {
            return Err(error);
        }
        let mut app = WordApp::new(Session::new(Document::new()), Services::default());
        app.ui.theme = if DARK.load(Ordering::Relaxed) {
            theme::Appearance::Dark
        } else {
            theme::Appearance::Light
        };
        app.ui.show_discord = false;
        app.disable_self_update();
        app.run("file.autosave", json!({"value": false}))?;
        app.open_from_platform(path, None)?;
        Ok(Self { app })
    }

    fn before(&mut self, ctx: &Context, _raw: &mut egui::RawInput) {
        embed::before_input(ctx, |out| self.app.frame_input(out));
    }

    fn logic(&mut self, ctx: &Context) {
        self.app.logic(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
        self.app.ui(ui);
    }

    fn dirty(&self) -> bool {
        self.app.session.dirty
    }

    fn save(&mut self, _commit_drafts: bool) -> Result<bool, String> {
        if !self.app.session.dirty {
            return Ok(false);
        }
        self.app.run("file.save", json!({})).map(|_| true)
    }

    fn reload(&mut self, _ctx: &egui::Context, path: &str) -> Result<(), String> {
        self.app.execute("file.close", json!({"force": true}))?;
        self.app.open_from_platform(path, None)?;
        Ok(())
    }

    fn set_dark(&mut self, dark: bool) {
        self.app.ui.theme = if dark {
            theme::Appearance::Dark
        } else {
            theme::Appearance::Light
        };
    }
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some(MCP_MODE) {
        match mcp::serve(std::env::args().skip(2)) {
            Ok(()) => std::process::exit(0),
            Err((code, message)) => {
                eprintln!("{message}");
                std::process::exit(code);
            }
        }
    }
    blank_editor_host::run::<Word>(FileKind::Word, env!("CARGO_PKG_VERSION"));
}
