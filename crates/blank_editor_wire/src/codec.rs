//! Writing and reading messages: a four byte big-endian length, then JSON, then any pixels.

use std::io::{Read, Write};

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::error::{ReadError, WriteError};
use crate::to_blank::ToBlank;
use crate::to_editor::ToEditor;

/// The largest JSON message body accepted, in bytes.
pub const MAX_MESSAGE_BYTES: usize = 8 * 1024 * 1024;

/// The largest width or height of a picture, in pixels.
pub const MAX_PICTURE_SIDE: u32 = 8192;

/// The largest picture pixel payload accepted, in bytes (4 bytes per pixel).
pub const MAX_PICTURE_BYTES: usize = 64 * 1024 * 1024;

/// Write one message from Blank to `writer`.
pub fn write_to_editor<W: Write>(writer: &mut W, message: &ToEditor) -> Result<(), WriteError> {
    write_frame(writer, message)
}

/// Write one message from an editor program to `writer`, with a picture's pixels after it.
pub fn write_to_blank<W: Write>(writer: &mut W, message: &ToBlank) -> Result<(), WriteError> {
    if let ToBlank::Picture {
        width,
        height,
        pixels,
        ..
    } = message
    {
        let expected = picture_byte_len(*width, *height).map_err(WriteError::Invalid)?;
        if pixels.len() != expected {
            return Err(WriteError::Invalid(format!(
                "a picture needs {expected} bytes of pixels, but {} were given",
                pixels.len()
            )));
        }
    }
    write_frame(writer, message)?;
    if let ToBlank::Picture { pixels, .. } = message {
        writer.write_all(pixels)?;
    }
    Ok(())
}

fn write_frame<W: Write, M: Serialize>(writer: &mut W, message: &M) -> Result<(), WriteError> {
    let body = serde_json::to_vec(message)?;
    if body.len() > MAX_MESSAGE_BYTES {
        return Err(WriteError::TooLarge {
            size: body.len(),
            limit: MAX_MESSAGE_BYTES,
        });
    }
    writer.write_all(&(body.len() as u32).to_be_bytes())?;
    writer.write_all(&body)?;
    Ok(())
}

/// Check a picture's sides and return how many pixel bytes it needs.
fn picture_byte_len(width: u32, height: u32) -> Result<usize, String> {
    if width == 0 || height == 0 {
        return Err("a picture has no width or no height".into());
    }
    if width > MAX_PICTURE_SIDE || height > MAX_PICTURE_SIDE {
        return Err(format!(
            "a picture is {width} by {height} pixels, over the {MAX_PICTURE_SIDE} pixel side limit"
        ));
    }
    let bytes = u64::from(width) * u64::from(height) * 4;
    if bytes > MAX_PICTURE_BYTES as u64 {
        return Err(format!(
            "a picture needs {bytes} bytes, over the {MAX_PICTURE_BYTES} byte limit"
        ));
    }
    Ok(bytes as usize)
}

/// The `type` names of every message Blank sends.
const TO_EDITOR_TYPES: &[&str] = &[
    "open",
    "resize",
    "pointer_moved",
    "pointer_left",
    "mouse_down",
    "mouse_up",
    "scroll",
    "pinch",
    "key_down",
    "key_up",
    "text_input",
    "copy",
    "cut",
    "paste",
    "focus",
    "theme",
    "picture_taken",
    "save",
    "reload",
    "close",
];

/// The `type` names of every message an editor program sends.
const TO_BLANK_TYPES: &[&str] = &[
    "hello",
    "opened",
    "open_failed",
    "picture",
    "cursor",
    "clipboard",
    "request_paste",
    "open_url",
    "dirty",
    "saved",
    "save_failed",
    "closed",
];

/// Read one message Blank sent to `reader`. Unknown message kinds from a newer peer are skipped.
pub fn read_from_blank<R: Read>(reader: &mut R) -> Result<ToEditor, ReadError> {
    read_known(reader, TO_EDITOR_TYPES)
}

fn read_known<R: Read, M: DeserializeOwned>(
    reader: &mut R,
    types: &[&str],
) -> Result<M, ReadError> {
    loop {
        let value = read_value(reader)?;
        if types.contains(&message_type(&value)?) {
            return Ok(serde_json::from_value(value)?);
        }
    }
}

fn read_value<R: Read>(reader: &mut R) -> Result<Value, ReadError> {
    let length = read_length(reader)?;
    if length > MAX_MESSAGE_BYTES {
        return Err(ReadError::TooLarge {
            size: length,
            limit: MAX_MESSAGE_BYTES,
        });
    }
    let mut body = vec![0u8; length];
    read_exact(reader, &mut body)?;
    Ok(serde_json::from_slice(&body)?)
}

fn message_type(value: &Value) -> Result<&str, ReadError> {
    value
        .get("type")
        .and_then(Value::as_str)
        .ok_or_else(|| ReadError::Invalid("a message has no type".into()))
}

fn read_length<R: Read>(reader: &mut R) -> Result<usize, ReadError> {
    let mut bytes = [0u8; 4];
    read_prefix(reader, &mut bytes)?;
    Ok(u32::from_be_bytes(bytes) as usize)
}

/// Read exactly `buffer.len()` bytes, reporting a clean end as [`ReadError::Closed`].
fn read_prefix<R: Read>(reader: &mut R, buffer: &mut [u8]) -> Result<(), ReadError> {
    let mut filled = 0;
    while filled < buffer.len() {
        match reader.read(&mut buffer[filled..]) {
            Ok(0) if filled == 0 => return Err(ReadError::Closed),
            Ok(0) => return Err(truncated()),
            Ok(count) => filled += count,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(error) => return Err(ReadError::Io(error)),
        }
    }
    Ok(())
}

/// Read exactly `buffer.len()` bytes, treating an early end as a broken message.
fn read_exact<R: Read>(reader: &mut R, buffer: &mut [u8]) -> Result<(), ReadError> {
    let mut filled = 0;
    while filled < buffer.len() {
        match reader.read(&mut buffer[filled..]) {
            Ok(0) => return Err(truncated()),
            Ok(count) => filled += count,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(error) => return Err(ReadError::Io(error)),
        }
    }
    Ok(())
}

fn truncated() -> ReadError {
    ReadError::Invalid("the connection ended in the middle of a message".into())
}

/// Read one message an editor program sent to `reader`. Unknown message kinds from a newer
/// peer are skipped, and a picture's raw bytes are read right after its JSON.
pub fn read_from_editor<R: Read>(reader: &mut R) -> Result<ToBlank, ReadError> {
    loop {
        let value = read_value(reader)?;
        let kind = message_type(&value)?;
        if !TO_BLANK_TYPES.contains(&kind) {
            continue;
        }
        let mut message: ToBlank = serde_json::from_value(value)?;
        if let ToBlank::Picture {
            width,
            height,
            pixels,
            ..
        } = &mut message
        {
            let length = picture_byte_len(*width, *height).map_err(ReadError::Invalid)?;
            let mut bytes = vec![0u8; length];
            read_exact(reader, &mut bytes)?;
            *pixels = bytes;
        }
        return Ok(message);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{CursorShape, Modifiers, MouseButton, Position};

    fn at() -> Position {
        Position { x: 12.5, y: 24.0 }
    }

    fn held() -> Modifiers {
        Modifiers {
            control: true,
            alt: false,
            shift: true,
            platform: false,
            function: true,
        }
    }

    #[test]
    fn messages_to_editor_round_trip() {
        let messages = [
            ToEditor::Open {
                path: "/tmp/notes.docx".into(),
                width: 800.0,
                height: 600.0,
                scale: 2.0,
                dark: true,
            },
            ToEditor::Resize {
                width: 640.0,
                height: 480.0,
                scale: 1.0,
            },
            ToEditor::PointerMoved { position: at() },
            ToEditor::PointerLeft,
            ToEditor::MouseDown {
                position: at(),
                button: MouseButton::Left,
                modifiers: held(),
            },
            ToEditor::MouseUp {
                position: at(),
                button: MouseButton::Middle,
                modifiers: held(),
            },
            ToEditor::Scroll {
                position: at(),
                delta_x: 1.0,
                delta_y: -30.0,
                modifiers: held(),
            },
            ToEditor::Pinch {
                position: at(),
                factor: 1.5,
            },
            ToEditor::KeyDown {
                key: "a".into(),
                modifiers: held(),
                repeat: true,
            },
            ToEditor::KeyUp {
                key: "cmd".into(),
                modifiers: held(),
            },
            ToEditor::TextInput { text: "hi".into() },
            ToEditor::Copy,
            ToEditor::Cut,
            ToEditor::Paste { text: "x".into() },
            ToEditor::Focus { focused: true },
            ToEditor::Theme { dark: false },
            ToEditor::PictureTaken { number: 4 },
            ToEditor::Save,
            ToEditor::Reload,
            ToEditor::Close,
        ];
        for message in messages {
            let mut buffer = Vec::new();
            write_to_editor(&mut buffer, &message).unwrap();
            let mut input = buffer.as_slice();
            assert_eq!(read_from_blank(&mut input).unwrap(), message);
            assert!(input.is_empty());
        }
    }

    #[test]
    fn messages_to_blank_round_trip() {
        let messages = [
            ToBlank::Hello {
                secret: "s3cret".into(),
                wire_version: crate::WIRE_VERSION,
                kind: crate::FileKind::Sheet,
                version: "1.0".into(),
            },
            ToBlank::Opened,
            ToBlank::OpenFailed {
                message: "Blank could not open the file.".into(),
            },
            ToBlank::Cursor {
                shape: CursorShape::ResizeNwSe,
            },
            ToBlank::Clipboard {
                text: "copied".into(),
            },
            ToBlank::RequestPaste,
            ToBlank::OpenUrl {
                url: "https://example.com".into(),
            },
            ToBlank::Dirty { dirty: true },
            ToBlank::Saved,
            ToBlank::SaveFailed {
                message: "Blank could not save the file.".into(),
            },
            ToBlank::Closed,
        ];
        for message in messages {
            let mut buffer = Vec::new();
            write_to_blank(&mut buffer, &message).unwrap();
            let mut input = buffer.as_slice();
            assert_eq!(read_from_editor(&mut input).unwrap(), message);
            assert!(input.is_empty());
        }
    }

    #[test]
    fn picture_pixels_follow_the_json() {
        let message = ToBlank::Picture {
            number: 9,
            width: 2,
            height: 1,
            pixels: vec![1, 2, 3, 4, 5, 6, 7, 8],
        };
        let mut buffer = Vec::new();
        write_to_blank(&mut buffer, &message).unwrap();
        let header_len = u32::from_be_bytes(buffer[..4].try_into().unwrap()) as usize;
        assert_eq!(&buffer[4 + header_len..], &[1, 2, 3, 4, 5, 6, 7, 8]);
        let mut input = buffer.as_slice();
        assert_eq!(read_from_editor(&mut input).unwrap(), message);
        assert!(input.is_empty());
    }

    #[test]
    fn closed_cut_off_and_unknown_messages() {
        let mut empty: &[u8] = &[];
        assert!(matches!(
            read_from_blank(&mut empty),
            Err(ReadError::Closed)
        ));

        let mut buffer = Vec::new();
        write_to_editor(&mut buffer, &ToEditor::Save).unwrap();
        let mut cut = &buffer[..buffer.len() - 1];
        assert!(matches!(
            read_from_blank(&mut cut),
            Err(ReadError::Invalid(_))
        ));
        let mut cut = &buffer[..2];
        assert!(matches!(
            read_from_blank(&mut cut),
            Err(ReadError::Invalid(_))
        ));

        let unknown = br#"{"type":"from_a_newer_peer","value":1}"#;
        let mut stream = (unknown.len() as u32).to_be_bytes().to_vec();
        stream.extend_from_slice(unknown);
        stream.extend_from_slice(&buffer);
        let mut input = stream.as_slice();
        assert_eq!(read_from_blank(&mut input).unwrap(), ToEditor::Save);
    }

    #[test]
    fn absurd_lengths_and_pictures_are_refused() {
        let length = ((MAX_MESSAGE_BYTES + 1) as u32).to_be_bytes().to_vec();
        assert!(matches!(
            read_from_blank(&mut length.as_slice()),
            Err(ReadError::TooLarge { .. })
        ));

        let header = br#"{"type":"picture","number":1,"width":100000,"height":100000}"#;
        let mut stream = (header.len() as u32).to_be_bytes().to_vec();
        stream.extend_from_slice(header);
        assert!(matches!(
            read_from_editor(&mut stream.as_slice()),
            Err(ReadError::Invalid(_))
        ));

        let bad = ToBlank::Picture {
            number: 1,
            width: 2,
            height: 2,
            pixels: vec![0; 4],
        };
        assert!(matches!(
            write_to_blank(&mut Vec::new(), &bad),
            Err(WriteError::Invalid(_))
        ));
    }
}
