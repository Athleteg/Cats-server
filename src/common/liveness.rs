use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant, SystemTime},
};

/// Must exceed MAX_POLL_INTERVAL (60s) + statement_timeout (30s).
const MAX_HEARTBEAT_AGE: Duration = Duration::from_secs(120);
/// Caps disk metadata writes under high queue throughput (~1ns atomic load otherwise).
const MIN_WRITE_INTERVAL_SECS: u64 = 5;

static EPOCH: std::sync::LazyLock<Instant> = std::sync::LazyLock::new(Instant::now);
static LAST_BEAT_SECS: AtomicU64 = AtomicU64::new(0);

pub fn heartbeat_path(worker_name: &str) -> PathBuf {
    std::env::var_os("WORKER_HEARTBEAT_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(format!("/tmp/cats-{worker_name}.heartbeat")))
}

/// Throttled process heartbeat for production worker loops.
pub fn beat(worker_name: &str) {
    let now_secs = EPOCH.elapsed().as_secs().saturating_add(1);
    let prev = LAST_BEAT_SECS.load(Ordering::Relaxed);

    if prev != 0 && now_secs.saturating_sub(prev) < MIN_WRITE_INTERVAL_SECS {
        return;
    }

    if LAST_BEAT_SECS
        .compare_exchange(prev, now_secs, Ordering::Relaxed, Ordering::Relaxed)
        .is_ok()
    {
        beat_at(&heartbeat_path(worker_name));
    }
}

/// Unthrottled atomic write (used by `beat` and unit tests).
pub fn beat_at(path: &Path) {
    let mut tmp_os: OsString = path.as_os_str().to_owned();
    tmp_os.push(format!(".tmp.{}", std::process::id()));
    let tmp = PathBuf::from(tmp_os);

    if std::fs::write(&tmp, b"ok\n").is_ok() && std::fs::rename(&tmp, path).is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
}

pub fn check(worker_name: &str) -> bool {
    is_healthy(&heartbeat_path(worker_name), MAX_HEARTBEAT_AGE)
}

pub fn is_healthy(path: &Path, max_age: Duration) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    let Ok(modified) = meta.modified() else {
        return false;
    };
    SystemTime::now()
        .duration_since(modified)
        .is_ok_and(|age| age <= max_age)
}
