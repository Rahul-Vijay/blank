//! Fixed names and numbers that Blank and editor programs both agree on.

/// The version of this wire. A program built for another number must not be used.
pub const WIRE_VERSION: u32 = 1;

/// The environment value holding the port Blank listens on at `127.0.0.1`.
pub const PORT_ENV: &str = "BLANK_EDITOR_PORT";

/// The environment value holding the fresh secret the program sends first.
pub const SECRET_ENV: &str = "BLANK_EDITOR_SECRET";

/// The command line mode that opens a file in an editor.
pub const EDIT_MODE: &str = "edit";

/// The command line mode that serves the editor's AI tools over stdio.
pub const MCP_MODE: &str = "mcp";
