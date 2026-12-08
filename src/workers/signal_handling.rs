#[cfg(unix)]
pub(super) async fn shutdown_signal() {
    use tokio::signal::unix::{SignalKind, signal};

    // Register a stream receiving Unix SIGTERM.
    // Docker and Kubernetes normally use SIGTERM.
    let mut terminate_signal =
        signal(SignalKind::terminate()).expect("failed to install SIGTERM handler");

    // Wait concurrently for either local Ctrl-C or SIGTERM.
    tokio::select! {
        res = tokio::signal::ctrl_c() => {
            res.expect("failed to install Ctrl-C handler");
        }

        _ = terminate_signal.recv() => {}
    }

    // Reaching this point means a shutdown signal arrived.
}

#[cfg(not(unix))]
pub(super) async fn shutdown_signal() {
    // Windows and other non-Unix targets do not use
    // tokio::signal::unix, so only Ctrl-C is handled here.
    tokio::signal::ctrl_c()
        .await
        .expect("failed to install Ctrl-C handler");
}
