//! The PDF editor program.

use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use blank_editor_host::{Editor, HostSink};
use blank_editor_wire::{FileKind, MCP_MODE, ToBlank};
use craft::host::{
    FileError, Files, Host, NoPickFiles, PendingPick, PickId, PickRequest, Picked, Wake,
    WriteIntent,
};
use craft::platform::clipboard::{
    Clipboard, ClipboardBackend, ClipboardError, ClipboardImage, Flavor, MemoryClipboard, TEXT,
};
use craft::platform::open::FileIntake;
use craft::platform::watch::FileWatch;
use craft::theme::ModeChoice;
use craft::ui::InstallSpec;
use craft::window::system::NoWindows;
use pdfcraft_automation::Automation;
use pdfcraft_automation::mcp::McpServer;
use pdfcraft_ui_egui::{APP_INFO, AppServices, PdfCraftApp, i18n};

/// The file service of this editor: no pickers, reads from disk, and saves through a synced
/// temporary file beside the target that is renamed over it.
struct SafeFiles {
    inner: NoPickFiles,
}

impl Files for SafeFiles {
    fn pick(&self, request: PickRequest) -> PickId {
        self.inner.pick(request)
    }

    fn take_answer(&self, id: PickId) -> Option<Picked> {
        self.inner.take_answer(id)
    }

    fn forget(&self, id: PickId) {
        self.inner.forget(id);
    }

    fn pending_pick(&self) -> Option<PendingPick> {
        self.inner.pending_pick()
    }

    fn read(&self, path: &Path) -> Result<Vec<u8>, FileError> {
        self.inner.read(path)
    }

    fn write(&self, path: &Path, bytes: &[u8], _intent: WriteIntent) -> Result<bool, FileError> {
        atomic_write(path, bytes)
            .map(|()| false)
            .map_err(|error| FileError::Other(format!("{}: {error}", path.display())))
    }

    fn exists(&self, path: &Path) -> bool {
        self.inner.exists(path)
    }

    fn last_folder(&self, purpose: &str) -> Option<PathBuf> {
        self.inner.last_folder(purpose)
    }

    fn save(&self, request: PickRequest, bytes: Vec<u8>) -> PickId {
        self.inner.save(request, bytes)
    }

    fn can_pick(&self) -> bool {
        self.inner.can_pick()
    }

    fn browser_saves(&self) -> bool {
        self.inner.browser_saves()
    }
}

/// Write `bytes` to a new temporary file in `path`'s folder, sync it, then rename it over `path`.
fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let dir = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut attempt = 0u32;
    loop {
        let temporary = dir.join(format!(".blank-save-{}-{attempt}.tmp", std::process::id()));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
        {
            Ok(mut file) => {
                let written = file.write_all(bytes).and_then(|()| file.sync_all());
                drop(file);
                let outcome = written.and_then(|()| std::fs::rename(&temporary, path));
                if outcome.is_err() {
                    let _ = std::fs::remove_file(&temporary);
                }
                return outcome;
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists && attempt < 1000 => {
                attempt += 1;
            }
            Err(error) => return Err(error),
        }
    }
}

/// An in-memory clipboard that also hands copied text to Blank.
struct BlankClipboard {
    inner: MemoryClipboard,
    sink: HostSink,
}

impl ClipboardBackend for BlankClipboard {
    fn write(&mut self, flavors: &[Flavor]) -> Result<usize, ClipboardError> {
        if let Some(text) = flavors
            .iter()
            .find(|flavor| flavor.mime == TEXT)
            .and_then(|flavor| std::str::from_utf8(&flavor.data).ok())
        {
            self.sink.send(ToBlank::Clipboard {
                text: text.to_string(),
            });
        }
        self.inner.write(flavors)
    }

    fn read(&mut self, mimes: &[&str], limit: u64) -> Result<Option<Flavor>, ClipboardError> {
        self.inner.read(mimes, limit)
    }

    fn read_image(&mut self, limit: u64) -> Result<Option<ClipboardImage>, ClipboardError> {
        self.inner.read_image(limit)
    }

    fn read_files(&mut self, limit: usize) -> Result<Option<Vec<PathBuf>>, ClipboardError> {
        self.inner.read_files(limit)
    }

    fn has(&mut self, mimes: &[&str]) -> bool {
        self.inner.has(mimes)
    }

    fn formats(&mut self) -> Vec<String> {
        self.inner.formats()
    }
}

struct Pdf {
    app: PdfCraftApp,
    frame: eframe::Frame,
    ctx: egui::Context,
    dirty: Arc<AtomicBool>,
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

    fn open(ctx: &egui::Context, path: &str, host: &HostSink) -> Result<Self, String> {
        let wake = Wake::none();
        let clipboard = Clipboard::new(BlankClipboard {
            inner: MemoryClipboard::default(),
            sink: host.clone(),
        });
        let (intake, _) = FileIntake::new(wake.clone());
        let watch = FileWatch::new(wake.clone());
        let services = AppServices::new(wake, clipboard, None, None, intake, watch);
        let host = Host::builder(APP_INFO)
            .i18n(i18n::host_catalogs())
            .files(Arc::new(SafeFiles {
                inner: NoPickFiles::default(),
            }))
            .build();
        let mut app = PdfCraftApp::with_host(Arc::new(host), services);
        app.embedded = true;
        app.ask_to_lock_signatures = false;
        let dirty = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&dirty);
        app.host_dirty = Some(Box::new(move |is_dirty| {
            flag.store(is_dirty, Ordering::Relaxed)
        }));
        Pdf::open_document(ctx, &mut app, path)?;
        Ok(Self {
            app,
            frame: eframe::Frame::_new_kittest(),
            ctx: ctx.clone(),
            dirty,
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
        self.dirty.load(Ordering::Relaxed)
    }

    fn save(&mut self, _commit_drafts: bool) -> Result<bool, String> {
        if !self.dirty() {
            return Ok(false);
        }
        if self
            .app
            .save_active(&self.ctx, pdfcraft_ui_egui::SaveTarget::InPlace)
        {
            self.dirty.store(false, Ordering::Relaxed);
            Ok(true)
        } else {
            Err("The file could not be saved.".into())
        }
    }

    fn reload(&mut self, ctx: &egui::Context, path: &str) -> Result<(), String> {
        self.app.close_tab(0);
        self.dirty.store(false, Ordering::Relaxed);
        let result = Pdf::open_document(ctx, &mut self.app, path);
        if result.is_err() {
            self.app.close_tab(0);
        }
        result
    }

    fn set_dark(&mut self, dark: bool) {
        self.app.set_theme_preference(if dark {
            ModeChoice::Dark
        } else {
            ModeChoice::Light
        });
    }
}

fn mcp(args: &[String]) -> Result<(), String> {
    let mut roots = Vec::new();
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        if arg == "--root" {
            let dir = args
                .get(index + 1)
                .ok_or_else(|| "--root needs a folder.".to_string())?;
            roots.push(PathBuf::from(dir));
            index += 2;
        } else if let Some(dir) = arg.strip_prefix("--root=") {
            if dir.is_empty() {
                return Err("--root needs a folder.".to_string());
            }
            roots.push(PathBuf::from(dir));
            index += 1;
        } else {
            return Err(format!("Unknown option `{arg}`. Use --root <folder>."));
        }
    }
    if roots.is_empty() {
        return Err("This program needs a folder with --root <folder>.".to_string());
    }
    if roots.len() > 1 {
        return Err("Only one folder can be given with --root.".to_string());
    }
    let folder = &roots[0];
    let automation = Automation::new()
        .with_root(folder)
        .map_err(|error| format!("The folder {} cannot be used: {error}", folder.display()))?;
    let mut server = McpServer::new(automation).with_compact(true);
    server
        .serve(std::io::stdin().lock(), std::io::stdout().lock())
        .map_err(|error| format!("The tools could not run: {error}"))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some(MCP_MODE) {
        if let Err(message) = mcp(&args[1..]) {
            eprintln!("{message}");
            std::process::exit(2);
        }
        std::process::exit(0);
    }
    blank_editor_host::run::<Pdf>(FileKind::Pdf, env!("CARGO_PKG_VERSION"));
}
