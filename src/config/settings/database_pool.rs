use crate::config::{ConfigError, FromEnv, env_var};

/// Pool sizes and connection budget. Contains no secrets, so it is safe to log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DatabasePoolSettings {
    api_max_connections: u32,
    worker_max_connections: u32,
    api_replicas: u32,
    worker_replicas: u32,
    headroom: u32,
}

impl DatabasePoolSettings {
    /// Sanity upper bound per pool. Catches typos like 1000 instead of 10.
    pub const MAX_POOL_SIZE: u32 = 200;
    pub const MAX_REPLICAS: u32 = 100;

    /// The single validated constructor, used by `from_env` and by tests.
    pub fn new(
        api_max_connections: u32,
        worker_max_connections: u32,
        api_replicas: u32,
        worker_replicas: u32,
        headroom: u32,
    ) -> Result<Self, ConfigError> {
        use env_var::check_range;
        Ok(Self {
            api_max_connections: check_range(
                "DATABASE_API_MAX_CONNECTIONS",
                api_max_connections,
                1..=Self::MAX_POOL_SIZE,
            )?,
            worker_max_connections: check_range(
                "DATABASE_WORKER_MAX_CONNECTIONS",
                worker_max_connections,
                1..=Self::MAX_POOL_SIZE,
            )?,
            api_replicas: check_range(
                "DATABASE_API_REPLICAS",
                api_replicas,
                1..=Self::MAX_REPLICAS,
            )?,
            // 0 = no worker deployed.
            worker_replicas: check_range(
                "DATABASE_WORKER_REPLICAS",
                worker_replicas,
                0..=Self::MAX_REPLICAS,
            )?,
            headroom: check_range(
                "DATABASE_CONNECTION_HEADROOM",
                headroom,
                0..=Self::MAX_POOL_SIZE,
            )?,
        })
    }

    pub fn api_max_connections(&self) -> u32 {
        self.api_max_connections
    }

    pub fn worker_max_connections(&self) -> u32 {
        self.worker_max_connections
    }

    /// Total connections the whole deployment may open at peak.
    pub fn required_connections(&self) -> u32 {
        self.api_max_connections
            .saturating_mul(self.api_replicas)
            .saturating_add(
                self.worker_max_connections
                    .saturating_mul(self.worker_replicas),
            )
            .saturating_add(self.headroom)
    }
}

impl FromEnv for DatabasePoolSettings {
    fn from_env() -> Result<Self, ConfigError> {
        Self::new(
            env_var::parse("DATABASE_API_MAX_CONNECTIONS")?,
            env_var::parse("DATABASE_WORKER_MAX_CONNECTIONS")?,
            env_var::parse("DATABASE_API_REPLICAS")?,
            env_var::parse("DATABASE_WORKER_REPLICAS")?,
            env_var::parse("DATABASE_CONNECTION_HEADROOM")?,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn required_connections_single_server() {
        let s = DatabasePoolSettings::new(10, 5, 1, 1, 10).unwrap();
        assert_eq!(s.required_connections(), 25);
    }

    #[test]
    fn required_connections_scaled() {
        let s = DatabasePoolSettings::new(10, 5, 4, 2, 10).unwrap();
        assert_eq!(s.required_connections(), 60);
    }

    #[test]
    fn worker_replicas_may_be_zero() {
        let s = DatabasePoolSettings::new(10, 5, 1, 0, 10).unwrap();
        assert_eq!(s.required_connections(), 20);
    }

    #[test]
    fn rejects_invalid_values() {
        assert!(matches!(
            DatabasePoolSettings::new(0, 5, 1, 1, 10),
            Err(ConfigError::Invalid {
                var: "DATABASE_API_MAX_CONNECTIONS",
                ..
            })
        ));
        assert!(matches!(
            DatabasePoolSettings::new(10, 1000, 1, 1, 10),
            Err(ConfigError::Invalid {
                var: "DATABASE_WORKER_MAX_CONNECTIONS",
                ..
            })
        ));
        assert!(matches!(
            DatabasePoolSettings::new(10, 5, 0, 1, 10),
            Err(ConfigError::Invalid {
                var: "DATABASE_API_REPLICAS",
                ..
            })
        ));
    }
}
