use crate::common::TestApp;
use crate::support::flow;
use std::time::Duration;

#[tokio::test]
async fn liveness_and_readiness_reflect_database_availability() {
    let app = TestApp::spawn_app().await;
    let session = app.new_session();

    let live = flow::get_liveness(&session).await;
    assert_eq!(live.status(), 200);
    assert_eq!(live.content_length(), Some(0));

    let ready = flow::get_readiness(&session).await;
    assert_eq!(ready.status(), 200);
    assert_eq!(ready.content_length(), Some(0));

    // Simulate database outage by closing the API pool.
    app.db_pool.close().await;

    // Liveness stays 200 (process alive); readiness flips to 503 (withdraw from LB).
    assert_eq!(flow::get_liveness(&session).await.status(), 200);
    assert_eq!(flow::get_readiness(&session).await.status(), 503);
}

#[test]
fn worker_heartbeat_file_tracks_liveness() {
    let path = std::env::temp_dir().join(format!("cats-hb-{}.test", uuid::Uuid::new_v4()));
    assert!(!cats::common::liveness::is_healthy(
        &path,
        Duration::from_secs(5)
    ));

    cats::common::liveness::beat_at(&path);
    assert!(cats::common::liveness::is_healthy(
        &path,
        Duration::from_secs(5)
    ));

    let _ = std::fs::remove_file(&path);
}
