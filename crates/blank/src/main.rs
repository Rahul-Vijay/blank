#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use std::ffi::OsStr;
use std::process::ExitCode;

use tracing_subscriber::EnvFilter;

fn main() -> ExitCode {
    let first = std::env::args_os().nth(1);
    // The app starts this same program again as its Blank server.
    if first.as_deref() == Some(OsStr::new(blank_protocol::SERVER_FLAG))
        && let Some(ended) = blank_server::run_if_asked()
    {
        return ended;
    }

    let filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("blank=info,warn"));

    tracing_subscriber::fmt().with_env_filter(filter).init();

    let opening = first.map(blank::hand_over::command_line_path);
    if let Some(path) = &opening
        && let Some(folder) = blank::store::state_folder()
        && blank::hand_over::hand_over(&folder, path)
    {
        return ExitCode::SUCCESS;
    }
    blank::run(opening);
    ExitCode::SUCCESS
}
