//! The edit-mode connection, frame loop and saving.

use std::net::TcpStream;

use blank_editor_wire::{
    FileKind, PORT_ENV, SECRET_ENV, ToBlank, ToEditor, WIRE_VERSION, read_from_blank,
    write_to_blank,
};

use crate::{Editor, HostSink};

/// Run the edit mode for editor `E`.
pub(crate) fn edit<E: Editor>(kind: FileKind, version: &'static str) -> Result<(), String> {
    let _ = std::mem::size_of::<E>();
    let port: u16 = std::env::var(PORT_ENV)
        .map_err(|_| format!("Blank did not say which port to use ({PORT_ENV})."))?
        .parse()
        .map_err(|_| format!("Blank did not give a valid port in {PORT_ENV}."))?;
    let secret = std::env::var(SECRET_ENV)
        .map_err(|_| format!("Blank did not give the connection secret in {SECRET_ENV}."))?;
    let sink = HostSink::new();
    let mut stream = TcpStream::connect(("127.0.0.1", port))
        .map_err(|error| format!("Blank could not be reached on port {port}: {error}"))?;
    write_to_blank(
        &mut stream,
        &ToBlank::Hello {
            secret,
            wire_version: WIRE_VERSION,
            kind,
            version: version.to_string(),
        },
    )
    .map_err(|error| format!("could not say hello to Blank: {error}"))?;
    loop {
        match read_from_blank(&mut stream) {
            Ok(ToEditor::Close) => {
                let _ = write_to_blank(&mut stream, &ToBlank::Closed);
                return Ok(());
            }
            Ok(_) => {}
            Err(blank_editor_wire::ReadError::Closed) => return Ok(()),
            Err(error) => return Err(format!("could not read from Blank: {error}")),
        }
        for message in sink.drain() {
            write_to_blank(&mut stream, &message)
                .map_err(|error| format!("could not send a message: {error}"))?;
        }
    }
}
