mod provider;
mod worker_error;

use cats::common;
use worker_error::WorkerStartupError;

static ENV_FILTER_DEFAULT: &str = "info,cats=debug,sqlx=error";

fn main() -> Result<(), WorkerStartupError> {
    if std::env::args().any(|arg| arg == "--healthcheck") {
        std::process::exit(if common::liveness::check("announcement_worker") {
            0
        } else {
            1
        });
    }

    common::init_subscriber(ENV_FILTER_DEFAULT);
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("failed to build Tokio runtime")
        .block_on(provider::build())
}
