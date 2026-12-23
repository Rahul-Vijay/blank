//! Writing and reading messages: a four byte big-endian length, then JSON, then any pixels.

use std::io::Write;

use serde::Serialize;

use crate::error::WriteError;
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
