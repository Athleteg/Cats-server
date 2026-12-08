//! Startup check: does the planned connection usage fit the Postgres server?
//! It never fails startup. It only logs, so a deploy is never blocked by it.

use crate::config::DatabasePoolSettings;
use sqlx::PgPool;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BudgetStatus {
    Ok,
    /// Above 80% of available connections: fine today, plan before scaling.
    NearLimit,
    /// Under peak load, Postgres will reject connections ("too many clients").
    Exceeded,
}

#[derive(Debug, Clone, Copy)]
struct BudgetReport {
    required: u32,
    /// max_connections - superuser_reserved_connections - reserved_connections
    available: u32,
}

impl BudgetReport {
    fn status(&self) -> BudgetStatus {
        // u64 to avoid overflow; required > 80% of available => NearLimit.
        let required = u64::from(self.required);
        let available = u64::from(self.available);
        if required > available {
            BudgetStatus::Exceeded
        } else if required * 10 > available * 8 {
            BudgetStatus::NearLimit
        } else {
            BudgetStatus::Ok
        }
    }
}

/// Logs whether the planned connection usage fits the server. Never fails.
pub async fn check_connection_budget(pool: &PgPool, settings: &DatabasePoolSettings) {
    let available = match fetch_available_connections(pool).await {
        Ok(available) => available,
        Err(error) => {
            tracing::warn!(%error, "Could not read Postgres connection limits; budget check skipped");
            return;
        }
    };

    let report = BudgetReport {
        required: settings.required_connections(),
        available,
    };

    match report.status() {
        BudgetStatus::Ok => tracing::info!(
            required = report.required,
            available = report.available,
            "Postgres connection budget OK"
        ),
        BudgetStatus::NearLimit => tracing::warn!(
            required = report.required,
            available = report.available,
            ?settings,
            "Postgres connection budget above 80%: plan capacity before scaling"
        ),
        BudgetStatus::Exceeded => tracing::error!(
            required = report.required,
            available = report.available,
            ?settings,
            "Postgres connection budget EXCEEDED: under peak load new connections \
             will be rejected with 'too many clients'"
        ),
    }
}

async fn fetch_available_connections(pool: &PgPool) -> Result<u32, sqlx::Error> {
    // `reserved_connections` exists only on PG 16+, hence missing_ok = true.
    let (max_conn, superuser_reserved, reserved): (i32, i32, i32) = sqlx::query_as(
        "SELECT current_setting('max_connections')::int4, \
                current_setting('superuser_reserved_connections')::int4, \
                COALESCE(current_setting('reserved_connections', true), '0')::int4",
    )
    .fetch_one(pool)
    .await?;

    Ok(u32::try_from(max_conn - superuser_reserved - reserved).unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(required: u32, available: u32) -> BudgetReport {
        BudgetReport {
            required,
            available,
        }
    }

    #[test]
    fn status_thresholds() {
        assert_eq!(report(30, 97).status(), BudgetStatus::Ok);
        assert_eq!(report(80, 100).status(), BudgetStatus::Ok);
        assert_eq!(report(81, 100).status(), BudgetStatus::NearLimit);
        assert_eq!(report(100, 100).status(), BudgetStatus::NearLimit);
        assert_eq!(report(101, 100).status(), BudgetStatus::Exceeded);
    }

    #[test]
    fn zero_available_is_exceeded() {
        assert_eq!(report(1, 0).status(), BudgetStatus::Exceeded);
    }

    #[test]
    fn no_overflow_on_large_values() {
        assert_eq!(report(u32::MAX, u32::MAX).status(), BudgetStatus::NearLimit);
    }
}
