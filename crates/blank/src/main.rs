use std::process::ExitCode;

use tracing_subscriber::EnvFilter;

fn main() -> ExitCode {
    // The app starts this same program again as its Blank server.
    if let Some(ended) = blank_server::run_if_asked() {
        return ended;
    }

    let filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("blank=info,warn"));

    tracing_subscriber::fmt().with_env_filter(filter).init();

    blank::run();
    ExitCode::SUCCESS
}
