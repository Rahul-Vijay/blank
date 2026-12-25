//! Making an empty Excel, Word or PDF file through its editor program.

use std::path::Path;

use blank_editor_wire::FileKind;
use serde_json::{Value, json};

use crate::tools::{ToolAnswer, ToolClient, ToolError};

/// Why an empty file could not be made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MakeError {
    /// The editor program did not start, stopped, refused the work or answered wrongly.
    Failed,
    /// The editor program did not answer in time.
    TimedOut,
}

/// Makes an empty file of `kind` at `path` with the editor program at `program`: one empty
/// sheet for Excel, an empty document for Word, and one blank page in the editor's default
/// size for PDF. An existing file at `path` is replaced.
pub fn make_empty(kind: FileKind, program: &Path, path: &Path) -> Result<(), MakeError> {
    let path_text = path.to_str().ok_or(MakeError::Failed)?;
    let folder = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let roots = [folder.to_path_buf()];
    let client = ToolClient::start(program, &roots).map_err(error_of)?;
    let result = match kind {
        FileKind::Sheet => {
            call(&client, "new_workbook", json!({}))?;
            call(&client, "save_workbook", json!({ "path": path_text }))?;
            Ok(())
        }
        FileKind::Word => {
            call(&client, "new_document", json!({}))?;
            call(&client, "save_document", json!({ "path": path_text }))?;
            Ok(())
        }
        FileKind::Pdf => {
            let created = call(&client, "doc_create", json!({ "from": "blank" }))?;
            let doc = doc_id(&created).ok_or(MakeError::Failed)?;
            call(
                &client,
                "doc_save",
                json!({ "doc": doc, "path": path_text }),
            )?;
            Ok(())
        }
    };
    client.end();
    result
}

/// Calls one tool of the editor and fails when it reports an error.
fn call(client: &ToolClient, tool: &str, arguments: Value) -> Result<ToolAnswer, MakeError> {
    let answer = client.call(tool, arguments).map_err(error_of)?;
    if answer.is_error {
        tracing::warn!(tool, text = %answer.text, "an editor program could not make a new file");
        return Err(MakeError::Failed);
    }
    Ok(answer)
}

/// The document id in the answer to `doc_create`.
fn doc_id(answer: &ToolAnswer) -> Option<u64> {
    let reply: Value = serde_json::from_str(&answer.text).ok()?;
    reply.get("doc").and_then(Value::as_u64)
}

fn error_of(error: ToolError) -> MakeError {
    match error {
        ToolError::Stopped => MakeError::Failed,
        ToolError::TimedOut => MakeError::TimedOut,
    }
}
