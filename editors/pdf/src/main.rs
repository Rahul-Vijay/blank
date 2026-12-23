//! The PDF editor program.

use blank_editor_host::{Editor, HostSink};
use blank_editor_wire::FileKind;

struct Pdf;

impl Editor for Pdf {
    fn setup(_ctx: &egui::Context, _dark: bool) {}

    fn open(_ctx: &egui::Context, _path: &str, _host: &HostSink) -> Result<Self, String> {
        Err("The PDF editor is not ready yet.".into())
    }

    fn before(&mut self, _ctx: &egui::Context, _raw: &mut egui::RawInput) {}

    fn logic(&mut self, _ctx: &egui::Context) {}

    fn ui(&mut self, _ui: &mut egui::Ui) {}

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
