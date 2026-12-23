//! The library every editor program is built on.
//!
//! An editor program supplies an [`Editor`] and calls [`run`] from its `main`. The host
//! connects to Blank, opens the file, draws the editor off screen, sends its pictures and
//! input, saves by itself and exits when Blank closes the connection or its standard input
//! closes.

use std::sync::{Arc, Mutex, PoisonError};

use blank_editor_wire::{EDIT_MODE, FileKind, MCP_MODE, ToBlank, WIRE_VERSION};

mod draw;
mod egui_compat;
mod gpu;
mod input;
mod keys;
mod run;

/// What an editor program gives the host.
///
/// Every method that touches egui or a file lives here, so the host never needs to know
/// which product is behind it.
pub trait Editor: Sized {
    /// Install the editor's egui setup and fonts on `ctx`; `dark` is the starting theme.
    fn setup(ctx: &egui::Context, dark: bool);

    /// Open the file at `path` in a new editor. Messages to Blank raised by the screen's
    /// host services (such as opening a web address) go through `host`.
    fn open(ctx: &egui::Context, path: &str, host: &HostSink) -> Result<Self, String>;

    /// The per-frame steps before `logic` and `ui`: the raw-input hook and before-input.
    fn before(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput);

    /// Per-frame logic, before the screen is laid out.
    fn logic(&mut self, ctx: &egui::Context);

    /// Lay out and draw the screen.
    fn ui(&mut self, ui: &mut egui::Ui);

    /// Whether the file has unsaved changes.
    fn dirty(&self) -> bool;

    /// Save to the file's own path. When `commit_drafts` is true, take in anything still being
    /// typed in first. Returns whether the file was written; an unchanged file is never written.
    fn save(&mut self, commit_drafts: bool) -> Result<bool, String>;

    /// Read the file at `path` from disk again, replacing the open document.
    fn reload(&mut self, ctx: &egui::Context, path: &str) -> Result<(), String>;

    /// Follow the screen's light or dark appearance.
    fn set_dark(&mut self, dark: bool);
}

/// A handle an editor's host services use to send a message to Blank.
#[derive(Clone)]
pub struct HostSink {
    queue: Arc<Mutex<Vec<ToBlank>>>,
}

impl HostSink {
    pub(crate) fn new() -> Self {
        Self {
            queue: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// Queue `message` for Blank.
    pub fn send(&self, message: ToBlank) {
        self.queue
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(message);
    }

    pub(crate) fn drain(&self) -> Vec<ToBlank> {
        std::mem::take(&mut *self.queue.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// Run an editor program: handle `--version` and `--licenses`, the command line mode, then
/// serve Blank.
///
/// This never returns; it ends the process with the right exit code.
pub fn run<E: Editor>(kind: FileKind, version: &'static str) -> ! {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("--version") => {
            println!(
                "{} {} {} wire {}",
                kind.program(),
                version,
                kind.key(),
                WIRE_VERSION
            );
            std::process::exit(0);
        }
        Some("--licenses") => {
            print!(
                "{}\n{}\n{}",
                include_str!("../../NOTICE.md"),
                include_str!("../../LICENSE-MIT"),
                include_str!("../../LICENSE-APACHE")
            );
            std::process::exit(0);
        }
        Some(EDIT_MODE) => {}
        Some(MCP_MODE) => {
            eprintln!("This editor does not support the mcp mode yet.");
            std::process::exit(2);
        }
        Some(other) => {
            eprintln!("Unknown mode `{other}`. Use `{EDIT_MODE}`.");
            std::process::exit(2);
        }
        None => {
            eprintln!("No mode given. Use `{EDIT_MODE}`.");
            std::process::exit(2);
        }
    }
    match run::edit::<E>(kind, version) {
        Ok(()) => std::process::exit(0),
        Err(message) => {
            eprintln!("{message}");
            std::process::exit(1);
        }
    }
}
