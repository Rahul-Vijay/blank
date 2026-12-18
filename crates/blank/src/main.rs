use tracing_subscriber::EnvFilter;

fn main() {
    let filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("blank=info,warn"));

    tracing_subscriber::fmt().with_env_filter(filter).init();

    blank::run();
}
