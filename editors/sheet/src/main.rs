//! The Excel editor program.

use blank_editor_host::{Editor, HostSink};
use blank_editor_wire::{FileKind, MCP_MODE, ToBlank};
use gridcraft_engine::Session;
use gridcraft_ui_egui::{Chrome, Services, SheetApp, clean_error, framework};
use serde_json::json;
use std::ffi::OsStr;

mod mcp;
struct Sheet {
    app: SheetApp,
}

impl Editor for Sheet {
    fn setup(ctx: &egui::Context, dark: bool) {
        framework::install_headless(ctx);
        SheetApp::setup_context(ctx, dark);
    }

    fn open(_ctx: &egui::Context, path: &str, host: &HostSink) -> Result<Self, String> {
        let sink = host.clone();
        let services = Services {
            open_url: Some(Box::new(move |url| {
                sink.send(ToBlank::OpenUrl {
                    url: url.to_string(),
                })
            })),
            ..Default::default()
        };
        let mut app = SheetApp::new(Session::new(), services);
        app.chrome = Chrome {
            title_bar: false,
            file_tab: false,
        };
        // Open straight through the engine and drop its message-box requests: the open
        // warnings belong in GridCraft's notice bar, not in a modal dialog over the sheet.
        let result = app
            .session
            .run("file.open", json!({"path": path}))
            .map_err(|error| clean_error(&error))?;
        let _ = app.session.take_ui_requests();
        app.after_open(Some(path), &result);
        app.after_engine();
        Ok(Self { app })
    }

    fn before(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        self.app.raw_input_hook(ctx, raw);
        self.app.before_input(ctx);
    }

    fn logic(&mut self, ctx: &egui::Context) {
        self.app.logic(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
        self.app.ui(ui);
    }

    fn dirty(&self) -> bool {
        self.app
            .session
            .active()
            .is_some_and(|document| document.is_dirty())
    }

    fn save(&mut self, commit_drafts: bool) -> Result<bool, String> {
        if commit_drafts {
            if !self.app.commit_edit(0, 0, false, false) {
                return Err(self
                    .app
                    .message
                    .take()
                    .map(|(_, message)| message)
                    .unwrap_or_else(|| "The cell being edited can't be entered.".into()));
            }
            self.app
                .commit_text_box_edit()
                .map_err(|error| clean_error(&error))?;
        }
        if !self
            .app
            .session
            .active()
            .is_some_and(|document| document.is_dirty())
        {
            return Ok(false);
        }
        self.app.store_view_state();
        let result = if commit_drafts {
            self.app.run("file.save", json!({}))
        } else {
            // What GridCraft's own AutoSave runs: save the workbook as it is, leaving a cell
            // or text box that is still being edited open.
            self.app.session.run("file.save", json!({}))
        };
        if commit_drafts {
            self.app.after_engine();
        }
        result.map(|_| true).map_err(|error| clean_error(&error))
    }

    fn reload(&mut self, _ctx: &egui::Context, path: &str) -> Result<(), String> {
        self.app.cancel_edit();
        self.app.cancel_text_box_edit();
        self.app
            .run("file.close", json!({"force": true, "document": true}))
            .map_err(|error| clean_error(&error))?;
        self.app.after_engine();
        let result = self
            .app
            .session
            .run("file.open", json!({"path": path}))
            .map_err(|error| clean_error(&error))?;
        let _ = self.app.session.take_ui_requests();
        self.app.after_open(Some(path), &result);
        self.app.after_engine();
        Ok(())
    }

    fn set_dark(&mut self, dark: bool) {
        self.app.ui.system_theme = false;
        self.app.ui.dark = dark;
    }
}

fn main() {
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() == Some(OsStr::new(MCP_MODE)) {
        std::process::exit(mcp::run(args));
    }
    blank_editor_host::run::<Sheet>(FileKind::Sheet, env!("CARGO_PKG_VERSION"));
}
