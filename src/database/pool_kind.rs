use std::time::Duration;

pub(super) enum PoolKind {
    Api,
    Worker,
    Maintenance,
}

#[derive(Clone, Copy)]
pub(super) struct PoolProfile {
    /// Shown in `pg_stat_activity` so you can tell API and worker sessions apart.
    pub(super) application_name: &'static str,
    /// Max wait for a free pooled connection before `PoolTimedOut`.
    pub(super) acquire_timeout: Duration,
    /// Close connections unused this long (min_connections is 0, the default).
    pub(super) idle_timeout: Duration,
    /// Recycle connections periodically (DB failover, memory bloat, DNS changes).
    pub(super) max_lifetime: Duration,
    /// Server-side cap on a single statement. Includes time spent waiting for locks.
    pub(super) statement_timeout: Duration,
    /// Server-side cap on waiting for a lock. `None` = covered by statement_timeout.
    pub(super) lock_timeout: Option<Duration>,
    /// Kill sessions that leave a transaction open and idle (releases row locks).
    pub(super) idle_in_transaction_timeout: Duration,
}

/// User-facing HTTP traffic: fail fast, lenient safety net on queries.
pub(super) const API_PROFILE: PoolProfile = PoolProfile {
    application_name: "API",
    // Well below the HTTP request timeout. On exhaustion, return 503 quickly
    // instead of queueing requests whose clients have already given up.
    acquire_timeout: Duration::from_secs(5),
    // Below typical LB/NAT idle-drop windows (~4-6 min).
    idle_timeout: Duration::from_secs(5 * 60),
    max_lifetime: Duration::from_secs(30 * 60),
    // Safety net only. Keep it <= the HTTP request timeout. Endpoints that
    // legitimately need longer (exports, reports) can raise it inside their
    // own transaction with `SET LOCAL statement_timeout = '...'`.
    statement_timeout: Duration::from_secs(30),
    lock_timeout: None,
    idle_in_transaction_timeout: Duration::from_secs(60),
};

/// Background queue workers: can wait for a connection, strict on locks.
pub(super) const WORKER_PROFILE: PoolProfile = PoolProfile {
    application_name: "WORKER",
    // Workers have no impatient client, so waiting longer is fine.
    acquire_timeout: Duration::from_secs(30),
    idle_timeout: Duration::from_secs(5 * 60),
    max_lifetime: Duration::from_secs(30 * 60),
    // Also covers claim/recovery/settlement queries without app-level timeouts.
    // Must exceed your slowest legitimate worker query (check pg_stat_statements).
    statement_timeout: Duration::from_secs(15),
    // Don't let workers pile up behind a lock (migration, user transaction).
    lock_timeout: Some(Duration::from_secs(3)),
    idle_in_transaction_timeout: Duration::from_secs(60),
};

/// Housekeeping: patient on acquire, strict on locks, bounded statements.
pub(super) const MAINTENANCE_PROFILE: PoolProfile = PoolProfile {
    application_name: "MAINTENANCE",
    acquire_timeout: Duration::from_secs(30),
    idle_timeout: Duration::from_secs(5 * 60),
    max_lifetime: Duration::from_secs(30 * 60),
    // Bounds every purge batch server-side; replaces app-level timeouts.
    statement_timeout: Duration::from_secs(30),
    // Never queue behind user traffic or migrations.
    lock_timeout: Some(Duration::from_secs(3)),
    idle_in_transaction_timeout: Duration::from_secs(60),
};

impl PoolKind {
    pub(super) const fn profile(self) -> PoolProfile {
        match self {
            PoolKind::Api => API_PROFILE,
            PoolKind::Worker => WORKER_PROFILE,
            PoolKind::Maintenance => MAINTENANCE_PROFILE,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles_are_consistent() {
        for p in [API_PROFILE, WORKER_PROFILE, MAINTENANCE_PROFILE] {
            if let Some(lock) = p.lock_timeout {
                // Otherwise statement_timeout always fires first and lock_timeout never does.
                assert!(
                    lock < p.statement_timeout,
                    "{}: lock_timeout >= statement_timeout",
                    p.application_name
                );
            }
            assert!(
                p.idle_timeout < p.max_lifetime,
                "{}: idle_timeout >= max_lifetime",
                p.application_name
            );
        }
    }
}
