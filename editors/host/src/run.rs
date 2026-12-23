//! The edit-mode connection, frame loop and saving.

use std::{
    io::{BufReader, Read},
    net::TcpStream,
    sync::mpsc::{self, TryRecvError},
};

use blank_editor_wire::{
    FileKind, PORT_ENV, ReadError, SECRET_ENV, ToBlank, ToEditor, WIRE_VERSION, read_from_blank,
    write_to_blank,
};

use crate::{Editor, HostSink, gpu::Graphics};

enum Step {
    Continue,
    Exit,
}

enum Incoming {
    Message(ToEditor),
    Lost,
    StdinClosed,
}

/// Run the edit mode for editor `E`.
pub(crate) fn edit<E: Editor>(kind: FileKind, version: &'static str) -> Result<(), String> {
    let _ = std::mem::size_of::<E>();
    let port: u16 = std::env::var(PORT_ENV)
        .map_err(|_| format!("Blank did not say which port to use ({PORT_ENV})."))?
        .parse()
        .map_err(|_| format!("Blank did not give a valid port in {PORT_ENV}."))?;
    let secret = std::env::var(SECRET_ENV)
        .map_err(|_| format!("Blank did not give the connection secret in {SECRET_ENV}."))?;
    let stream = TcpStream::connect(("127.0.0.1", port))
        .map_err(|error| format!("Blank could not be reached on port {port}: {error}"))?;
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
            Ok(Step::Exit) | Err(()) => return Ok(()),
        }
        let Ok(incoming) = receiver.recv() else {
            return Ok(());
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
                Incoming::StdinClosed | Incoming::Lost => return Ok(()),
                Incoming::Message(message) => match host.handle(message, &mut out) {
                    Ok(Step::Continue) => {}
                    Ok(Step::Exit) | Err(()) => return Ok(()),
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
    failed: bool,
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
            failed: false,
        }
    }

    fn service(&mut self, _out: &mut TcpStream) -> Result<Step, ()> {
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
            ToEditor::Close => {
                let _ = write_out(out, &ToBlank::Closed);
                Ok(Step::Exit)
            }
            _ => Ok(Step::Continue),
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
                self.flush_sink(out)?;
                Ok(Step::Continue)
            }
            Err(reason) => {
                let message = one_sentence("Blank could not open the file", &reason);
                write_out(out, &ToBlank::OpenFailed { message })?;
                self.failed = true;
                Ok(Step::Continue)
            }
        }
    }

    fn flush_sink(&mut self, out: &mut TcpStream) -> Result<(), ()> {
        for message in self.sink.drain() {
            write_out(out, &message)?;
        }
        Ok(())
    }
}

fn write_out(out: &mut TcpStream, message: &ToBlank) -> Result<(), ()> {
    write_to_blank(out, message).map_err(|error| {
        eprintln!("Blank editor could not send a message: {error}");
    })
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
