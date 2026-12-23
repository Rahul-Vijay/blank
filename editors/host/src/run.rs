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

use crate::{Editor, HostSink};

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

    let sink = HostSink::new();
    loop {
        let Ok(incoming) = receiver.recv() else {
            return Ok(());
        };
        let mut batch = vec![incoming];
        loop {
            match receiver.try_recv() {
                Ok(event) => batch.push(event),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => break,
            }
        }
        for event in batch {
            match event {
                Incoming::StdinClosed | Incoming::Lost => return Ok(()),
                Incoming::Message(ToEditor::Close) => {
                    let _ = write_to_blank(&mut out, &ToBlank::Closed);
                    return Ok(());
                }
                Incoming::Message(_) => {}
            }
        }
        for message in sink.drain() {
            write_to_blank(&mut out, &message)
                .map_err(|error| format!("could not send a message: {error}"))?;
        }
    }
}
