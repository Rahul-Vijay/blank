//! The PDF editor program.

use std::path::Path;
use std::sync::Arc;

use blank_editor_host::{Editor, HostSink};
use blank_editor_wire::FileKind;
use craft::host::{Host, Wake};
use craft::platform::clipboard::{Clipboard, MemoryClipboard};
use craft::platform::open::FileIntake;
use craft::platform::watch::FileWatch;
use craft::ui::InstallSpec;
use craft::window::system::NoWindows;
use pdfcraft_ui_egui::{APP_INFO, AppServices, PdfCraftApp, i18n};

struct Pdf {
    app: PdfCraftApp,
    frame: eframe::Frame,
}

impl Pdf {
    fn open_document(ctx: &egui::Context, app: &mut PdfCraftApp, path: &str) -> Result<(), String> {
        let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
        let name = Path::new(path)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("document.pdf");
        app.open_bytes(ctx, name, Some(path.to_string()), bytes)
    }
}

impl Editor for Pdf {
    fn setup(ctx: &egui::Context, _dark: bool) {
        let spec = InstallSpec::new(
            craft::host::target::ShellInfo::default(),
            Arc::new(NoWindows),
        );
        if let Err(error) = craft::ui::shell::embed::install(
            ctx,
            spec,
            &pdfcraft_ui_egui::fonts::ui_fonts(i18n::Lang::EN),
        ) {
            eprintln!("The PDF editor could not set up its screen: {error}");
        }
    }

    fn open(ctx: &egui::Context, path: &str, _host: &HostSink) -> Result<Self, String> {
        let wake = Wake::none();
        let clipboard = Clipboard::new(MemoryClipboard::default());
        let (intake, _) = FileIntake::new(wake.clone());
        let watch = FileWatch::new(wake.clone());
        let services = AppServices::new(wake, clipboard, None, None, intake, watch);
        let host = Host::builder(APP_INFO).i18n(i18n::host_catalogs()).build();
        let mut app = PdfCraftApp::with_host(Arc::new(host), services);
        app.embedded = true;
        app.ask_to_lock_signatures = false;
        Pdf::open_document(ctx, &mut app, path)?;
        Ok(Self {
            app,
            frame: eframe::Frame::_new_kittest(),
        })
    }

    fn before(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        eframe::App::raw_input_hook(&mut self.app, ctx, raw);
    }

    fn logic(&mut self, ctx: &egui::Context) {
        eframe::App::logic(&mut self.app, ctx, &mut self.frame);
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
        eframe::App::ui(&mut self.app, ui, &mut self.frame);
    }

    fn dirty(&self) -> bool {
        false
    }

    fn save(&mut self, _commit_drafts: bool) -> Result<bool, String> {
        Ok(false)
    }

    fn reload(&mut self, _ctx: &egui::Context, _path: &str) -> Result<(), String> {
        Ok(())
    }

    fn set_dark(&mut self, _dark: bool) {}
}

fn main() {
    blank_editor_host::run::<Pdf>(FileKind::Pdf, env!("CARGO_PKG_VERSION"));
}
