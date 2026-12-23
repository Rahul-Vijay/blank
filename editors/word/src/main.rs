//! The Word editor program.

use blank_editor_host::{Editor, HostSink};
use blank_editor_wire::FileKind;

struct Word;

impl Editor for Word {
    fn setup(_ctx: &egui::Context, _dark: bool) {}

    fn open(_ctx: &egui::Context, _path: &str, _host: &HostSink) -> Result<Self, String> {
        Ok(Self)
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
    blank_editor_host::run::<Word>(FileKind::Word, env!("CARGO_PKG_VERSION"));
}
