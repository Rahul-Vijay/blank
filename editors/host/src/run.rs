//! The edit-mode connection, frame loop and saving.

use std::{
    io::{BufReader, Read},
    net::TcpStream,
    sync::mpsc::{self, RecvTimeoutError, TryRecvError},
    time::{Duration, Instant},
};

use blank_editor_wire::{
    FileKind, PORT_ENV, ReadError, SECRET_ENV, ToBlank, ToEditor, WIRE_VERSION, read_from_blank,
    write_to_blank,
};

use crate::{Editor, HostSink, gpu::Graphics, input::Input};

/// How long the person must stop changing things before the host saves by itself.
const AUTOSAVE_DELAY: Duration = Duration::from_millis(1500);

enum Step {
    Continue,
    Finish,
    Exit,
}

enum Incoming {
    Message(ToEditor),
    Lost,
    StdinClosed,
}

/// Run the edit mode for editor `E`.
pub(crate) fn edit<E: Editor>(kind: FileKind, version: &'static str) -> Result<(), String> {
    let port: u16 = std::env::var(PORT_ENV)
        .map_err(|_| format!("Blank did not say which port to use ({PORT_ENV})."))?
        .parse()
        .map_err(|_| format!("Blank did not give a valid port in {PORT_ENV}."))?;
    let secret = std::env::var(SECRET_ENV)
        .map_err(|_| format!("Blank did not give the connection secret in {SECRET_ENV}."))?;
    let stream = TcpStream::connect(("127.0.0.1", port))
        .map_err(|error| format!("Blank could not be reached on port {port}: {error}"))?;
    let _ = stream.set_nodelay(true);
    let mut out = stream
        .try_clone()
        .map_err(|error| format!("could not connect to Blank: {error}"))?;
    let read_stream = stream;
    write_to_blank(
        &mut out,
        &ToBlank::Hello {
            secret,
            wire_version: WIRE_VERSION,
            kind,
            version: version.to_string(),
        },
    )
    .map_err(|error| format!("could not say hello to Blank: {error}"))?;

    let (sender, receiver) = mpsc::channel::<Incoming>();
    let reader_sender = sender.clone();
    std::thread::spawn(move || {
        let mut reader = BufReader::new(read_stream);
        loop {
            match read_from_blank(&mut reader) {
                Ok(message) => {
                    if reader_sender.send(Incoming::Message(message)).is_err() {
                        break;
                    }
                }
                Err(ReadError::Closed) => {
                    let _ = reader_sender.send(Incoming::Lost);
                    break;
                }
                Err(error) => {
                    eprintln!("Blank editor connection failed: {error}");
                    let _ = reader_sender.send(Incoming::Lost);
                    break;
                }
            }
        }
    });
    std::thread::spawn(move || {
        let stdin = std::io::stdin();
        let mut stdin = stdin.lock();
        let mut bytes = [0u8; 64];
        loop {
            match stdin.read(&mut bytes) {
                Ok(0) => break,
                Ok(_) => continue,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
        let _ = sender.send(Incoming::StdinClosed);
    });

    let mut host = HostState::<E>::new();
    loop {
        match host.service(&mut out) {
            Ok(Step::Continue) => {}
            Ok(Step::Finish) => {
                host.finish(&mut out);
                return Ok(());
            }
            Ok(Step::Exit) => return Ok(()),
            Err(()) => {
                host.finish(&mut out);
                return Ok(());
            }
        }
        let deadline = host.deadline();
        let incoming = match deadline {
            Some(deadline) => {
                let now = Instant::now();
                if deadline <= now {
                    continue;
                }
                match receiver.recv_timeout(deadline - now) {
                    Ok(event) => event,
                    Err(RecvTimeoutError::Timeout) => continue,
                    Err(RecvTimeoutError::Disconnected) => {
                        host.finish(&mut out);
                        return Ok(());
                    }
                }
            }
            None => match receiver.recv() {
                Ok(event) => event,
                Err(_) => {
                    host.finish(&mut out);
                    return Ok(());
                }
            },
        };
        let mut batch = vec![incoming];
        loop {
            match receiver.try_recv() {
                Ok(event) => batch.push(event),
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => break,
            }
        }
        for event in batch {
            match event {
                Incoming::StdinClosed | Incoming::Lost => {
                    host.finish(&mut out);
                    return Ok(());
                }
                Incoming::Message(message) => match host.handle(message, &mut out) {
                    Ok(Step::Continue) => {}
                    Ok(Step::Finish) => {
                        host.finish(&mut out);
                        return Ok(());
                    }
                    Ok(Step::Exit) => return Ok(()),
                    Err(()) => {
                        host.finish(&mut out);
                        return Ok(());
                    }
                },
            }
        }
        if let Err(()) = host.flush_sink(&mut out) {
            return Ok(());
        }
    }
}

struct HostState<E: Editor> {
    editor: Option<E>,
    ctx: Option<egui::Context>,
    graphics: Option<Graphics>,
    sink: HostSink,
    size: (f32, f32),
    scale: f32,
    dark: bool,
    failed: bool,
    focused: bool,
    opened: bool,
    path: Option<String>,
    frame_wanted: bool,
    next_repaint: Option<Instant>,
    awaiting_picture: Option<u64>,
    picture_number: u64,
    last_cursor: Option<blank_editor_wire::CursorShape>,
    pending_events: Vec<egui::Event>,
    input: Input,
    user_input: bool,
    autosave_at: Option<Instant>,
    dirty_reported: bool,
    started: Instant,
}

impl<E: Editor> HostState<E> {
    fn new() -> Self {
        Self {
            editor: None,
            ctx: None,
            graphics: None,
            sink: HostSink::new(),
            size: (1.0, 1.0),
            scale: 1.0,
            dark: false,
            failed: false,
            focused: true,
            opened: false,
            path: None,
            frame_wanted: false,
            next_repaint: None,
            awaiting_picture: None,
            picture_number: 0,
            last_cursor: None,
            pending_events: Vec::new(),
            input: Input::new(),
            user_input: false,
            autosave_at: None,
            dirty_reported: false,
            started: Instant::now(),
        }
    }

    /// Whether the file is one Blank reads only, so the program never writes it.
    fn read_only(&self) -> bool {
        self.path
            .as_deref()
            .is_some_and(|path| !FileKind::saves_path(path))
    }

    fn deadline(&self) -> Option<Instant> {
        let mut deadline = self.next_repaint;
        if let Some(save) = self.autosave_at {
            deadline = Some(deadline.map_or(save, |current| current.min(save)));
        }
        deadline
    }

    fn service(&mut self, out: &mut TcpStream) -> Result<Step, ()> {
        if self.next_repaint.is_some_and(|at| at <= Instant::now()) {
            self.next_repaint = None;
            self.frame_wanted = true;
        }
        while self.frame_wanted && self.awaiting_picture.is_none() && self.editor.is_some() {
            let sent = self.draw_frame(out)?;
            if !sent && self.awaiting_picture.is_none() {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        if self.autosave_at.is_some_and(|at| at <= Instant::now()) {
            self.autosave_at = None;
            self.autosave(out)?;
        }
        Ok(Step::Continue)
    }

    fn handle(&mut self, message: ToEditor, out: &mut TcpStream) -> Result<Step, ()> {
        match message {
            ToEditor::Open {
                path,
                width,
                height,
                scale,
                dark,
            } => self.open(path, width, height, scale, dark, out),
            ToEditor::Close => Ok(Step::Finish),
            ToEditor::Resize {
                width,
                height,
                scale,
            } => {
                if width.is_finite() && width > 0.0 {
                    self.size.0 = width;
                }
                if height.is_finite() && height > 0.0 {
                    self.size.1 = height;
                }
                if scale.is_finite() && scale > 0.0 {
                    self.scale = scale;
                }
                self.frame_wanted = true;
                Ok(Step::Continue)
            }
            ToEditor::Theme { dark } => {
                self.dark = dark;
                if let Some(ctx) = &self.ctx {
                    ctx.set_theme(if dark {
                        egui::Theme::Dark
                    } else {
                        egui::Theme::Light
                    });
                }
                if let Some(editor) = self.editor.as_mut() {
                    editor.set_dark(dark);
                }
                self.frame_wanted = true;
                Ok(Step::Continue)
            }
            ToEditor::Focus { focused } => {
                self.focused = focused;
                let _ = self
                    .input
                    .push(&ToEditor::Focus { focused }, &mut self.pending_events);
                self.frame_wanted = true;
                Ok(Step::Continue)
            }
            ToEditor::Save => {
                self.save_now(out)?;
                Ok(Step::Continue)
            }
            ToEditor::Reload => {
                self.reload(out)?;
                Ok(Step::Continue)
            }
            ToEditor::PictureTaken { number } => {
                if self.awaiting_picture == Some(number) {
                    self.awaiting_picture = None;
                }
                Ok(Step::Continue)
            }
            input_message => {
                if self.input.push(&input_message, &mut self.pending_events) {
                    self.user_input = true;
                }
                self.frame_wanted = true;
                Ok(Step::Continue)
            }
        }
    }

    fn open(
        &mut self,
        path: String,
        width: f32,
        height: f32,
        scale: f32,
        dark: bool,
        out: &mut TcpStream,
    ) -> Result<Step, ()> {
        if self.editor.is_some() || self.failed {
            return Ok(Step::Continue);
        }
        if width.is_finite() && width > 0.0 {
            self.size.0 = width;
        }
        if height.is_finite() && height > 0.0 {
            self.size.1 = height;
        }
        if scale.is_finite() && scale > 0.0 {
            self.scale = scale;
        }
        self.dark = dark;
        self.path = Some(path.clone());
        let graphics = match Graphics::new() {
            Ok(graphics) => graphics,
            Err(reason) => {
                let message = format!("Blank could not open the file because {reason}.");
                let _ = write_to_blank(out, &ToBlank::OpenFailed { message });
                let _ = write_to_blank(out, &ToBlank::Closed);
                return Ok(Step::Exit);
            }
        };
        let ctx = egui::Context::default();
        E::setup(&ctx, dark);
        ctx.set_theme(if dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        });
        match E::open(&ctx, &path, &self.sink) {
            Ok(editor) => {
                self.editor = Some(editor);
                self.ctx = Some(ctx);
                self.graphics = Some(graphics);
                self.opened = false;
                self.frame_wanted = true;
                self.next_repaint = None;
                self.awaiting_picture = None;
                self.picture_number = 0;
                self.last_cursor = None;
                self.pending_events.clear();
                self.input = Input::new();
                self.user_input = false;
                self.autosave_at = None;
                self.dirty_reported = false;
                self.started = Instant::now();
                self.flush_sink(out)?;
                Ok(Step::Continue)
            }
            Err(reason) => {
                let message = one_sentence("Blank could not open the file", &reason);
                write_out(out, &ToBlank::OpenFailed { message })?;
                self.failed = true;
                self.ctx = None;
                self.graphics = None;
                Ok(Step::Continue)
            }
        }
    }

    fn draw_frame(&mut self, out: &mut TcpStream) -> Result<bool, ()> {
        if self.editor.is_none() {
            self.frame_wanted = false;
            return Ok(false);
        }
        let events = std::mem::take(&mut self.pending_events);
        let user_input = std::mem::take(&mut self.user_input);
        self.frame_wanted = false;
        let raw = crate::egui_compat::raw_input(
            self.size,
            self.scale,
            self.started.elapsed().as_secs_f64(),
            events,
            self.focused,
        );
        let pixel_size = pixel_size(self.size, self.scale);
        let (pixels, delay, wants_paste, cursor, commands) = {
            let editor = self.editor.as_mut().expect("an open editor has a screen");
            let ctx = self.ctx.as_ref().expect("an open editor has a context");
            let graphics = self
                .graphics
                .as_mut()
                .expect("an open editor has a graphics device");
            let mut raw = raw;
            editor.before(ctx, &mut raw);
            editor.logic(ctx);
            let mut full = ctx.run_ui(raw, |ui| editor.ui(ui));
            let jobs = ctx.tessellate(full.shapes, full.pixels_per_point);
            let pixels = match graphics.draw(
                &jobs,
                &full.textures_delta,
                pixel_size.0,
                pixel_size.1,
                full.pixels_per_point,
            ) {
                Ok(pixels) => pixels,
                Err(error) => {
                    eprintln!("Blank editor could not draw a picture: {error}");
                    return Err(());
                }
            };
            full.textures_delta.clear();
            let delay = full
                .viewport_output
                .get(&egui::ViewportId::ROOT)
                .map_or(Duration::MAX, |viewport| viewport.repaint_delay);
            let wants_paste = full
                .viewport_output
                .get(&egui::ViewportId::ROOT)
                .is_some_and(|viewport| {
                    viewport
                        .commands
                        .iter()
                        .any(|command| matches!(command, egui::ViewportCommand::RequestPaste))
                });
            let cursor = crate::keys::cursor_shape(full.platform_output.cursor_icon);
            let commands = std::mem::take(&mut full.platform_output.commands);
            (pixels, delay, wants_paste, cursor, commands)
        };

        self.flush_sink(out)?;
        for command in commands {
            match command {
                egui::OutputCommand::CopyText(text) => {
                    write_out(out, &ToBlank::Clipboard { text })?
                }
                egui::OutputCommand::OpenUrl(open) => {
                    write_out(out, &ToBlank::OpenUrl { url: open.url })?
                }
                _ => {}
            }
        }
        if self.last_cursor != Some(cursor) {
            write_out(out, &ToBlank::Cursor { shape: cursor })?;
            self.last_cursor = Some(cursor);
        }
        if wants_paste {
            write_out(out, &ToBlank::RequestPaste)?;
        }
        if !self.opened {
            if !picture_has_content(&pixels) {
                self.frame_wanted = true;
                return Ok(false);
            }
            self.opened = true;
            write_out(out, &ToBlank::Opened)?;
        }
        let number = self.picture_number.wrapping_add(1);
        self.picture_number = number;
        write_out(
            out,
            &ToBlank::Picture {
                number,
                width: pixel_size.0,
                height: pixel_size.1,
                pixels,
            },
        )?;
        self.awaiting_picture = Some(number);
        if delay.is_zero() {
            self.frame_wanted = true;
        } else if delay != Duration::MAX {
            let at = Instant::now() + delay;
            self.next_repaint = Some(self.next_repaint.map_or(at, |current| current.min(at)));
        }

        let dirty = !self.read_only() && self.editor.as_ref().is_some_and(|editor| editor.dirty());
        let newly_dirty = dirty && !self.dirty_reported;
        if dirty != self.dirty_reported {
            write_out(out, &ToBlank::Dirty { dirty })?;
            self.dirty_reported = dirty;
        }
        if dirty {
            if user_input || newly_dirty {
                self.autosave_at = Some(Instant::now() + AUTOSAVE_DELAY);
            }
        } else {
            self.autosave_at = None;
        }
        Ok(true)
    }

    fn autosave(&mut self, out: &mut TcpStream) -> Result<(), ()> {
        let outcome = if self.read_only() {
            None
        } else {
            match self.editor.as_mut() {
                Some(editor) if editor.dirty() => Some(editor.save(false)),
                _ => None,
            }
        };
        let Some(result) = outcome else {
            return self.report_dirty(out);
        };
        self.flush_sink(out)?;
        match result {
            Ok(wrote) => {
                if wrote {
                    write_out(out, &ToBlank::Saved)?;
                }
            }
            Err(reason) => {
                write_out(
                    out,
                    &ToBlank::SaveFailed {
                        message: one_sentence("Blank could not save the file", &reason),
                    },
                )?;
            }
        }
        self.report_dirty(out)
    }

    fn report_dirty(&mut self, out: &mut TcpStream) -> Result<(), ()> {
        let dirty = !self.read_only() && self.editor.as_ref().is_some_and(|editor| editor.dirty());
        if dirty != self.dirty_reported {
            write_out(out, &ToBlank::Dirty { dirty })?;
            self.dirty_reported = dirty;
        }
        if !dirty {
            self.autosave_at = None;
        }
        Ok(())
    }

    fn save_now(&mut self, out: &mut TcpStream) -> Result<(), ()> {
        self.autosave_at = None;
        if self.read_only() {
            self.frame_wanted = true;
            write_out(
                out,
                &ToBlank::SaveFailed {
                    message: one_sentence(
                        "Blank could not save the file",
                        "this kind of file is reading only",
                    ),
                },
            )?;
            return self.report_dirty(out);
        }
        let result = match self.editor.as_mut() {
            Some(editor) => editor.save(true),
            None => return Ok(()),
        };
        self.frame_wanted = true;
        self.flush_sink(out)?;
        match result {
            Ok(_) => write_out(out, &ToBlank::Saved)?,
            Err(reason) => write_out(
                out,
                &ToBlank::SaveFailed {
                    message: one_sentence("Blank could not save the file", &reason),
                },
            )?,
        }
        self.report_dirty(out)
    }

    fn reload(&mut self, out: &mut TcpStream) -> Result<(), ()> {
        let Some(editor) = self.editor.as_mut() else {
            return Ok(());
        };
        let ctx = self.ctx.as_ref().expect("an open editor has a context");
        let Some(path) = self.path.clone() else {
            return Ok(());
        };
        let result = editor.reload(ctx, &path);
        self.autosave_at = None;
        self.flush_sink(out)?;
        match result {
            Ok(()) => {
                self.frame_wanted = true;
                self.report_dirty(out)?;
            }
            Err(reason) => {
                write_out(
                    out,
                    &ToBlank::OpenFailed {
                        message: one_sentence("Blank could not open the file", &reason),
                    },
                )?;
            }
        }
        Ok(())
    }

    fn flush_sink(&mut self, out: &mut TcpStream) -> Result<(), ()> {
        for message in self.sink.drain() {
            write_out(out, &message)?;
        }
        Ok(())
    }

    fn finish(&mut self, out: &mut TcpStream) {
        if !self.read_only()
            && let Some(editor) = self.editor.as_mut()
        {
            match editor.save(true) {
                Ok(wrote) => {
                    if wrote {
                        let _ = write_to_blank(out, &ToBlank::Saved);
                    }
                }
                Err(reason) => {
                    let _ = write_to_blank(
                        out,
                        &ToBlank::SaveFailed {
                            message: one_sentence("Blank could not save the file", &reason),
                        },
                    );
                }
            }
        }
        let _ = write_to_blank(out, &ToBlank::Closed);
    }
}

fn write_out(out: &mut TcpStream, message: &ToBlank) -> Result<(), ()> {
    write_to_blank(out, message).map_err(|error| {
        eprintln!("Blank editor could not send a message: {error}");
    })
}

fn pixel_size(size: (f32, f32), scale: f32) -> (u32, u32) {
    let width = (size.0 * scale).round();
    let height = (size.1 * scale).round();
    let width = if width.is_finite() && width >= 1.0 {
        width as u32
    } else {
        1
    };
    let height = if height.is_finite() && height >= 1.0 {
        height as u32
    } else {
        1
    };
    (width, height)
}

fn picture_has_content(pixels: &[u8]) -> bool {
    let Some(first) = pixels.get(..4) else {
        return false;
    };
    pixels.chunks_exact(4).any(|pixel| pixel != first)
}

fn one_sentence(prefix: &str, reason: &str) -> String {
    let reason = reason.split_whitespace().collect::<Vec<_>>().join(" ");
    let reason = reason.trim_end_matches('.');
    if reason.is_empty() {
        format!("{prefix}.")
    } else {
        format!("{prefix}: {reason}.")
    }
}
