use serde::{Deserialize, Serialize};
use sqlx::postgres::PgPoolOptions;
use std::time::Duration;

pub type PgPool = sqlx::PgPool;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PgConfig {
    pub database_url: String,
    pub max_connections: u32,
    pub min_connections: u32,
    pub acquire_timeout_secs: u64,
    pub idle_timeout_secs: u64,
    pub max_lifetime_secs: u64,
}

impl Default for PgConfig {
    fn default() -> Self {
        Self {
            database_url: String::new(),
            max_connections: 20,
            min_connections: 2,
            acquire_timeout_secs: 5,
            idle_timeout_secs: 600,
            max_lifetime_secs: 1800,
        }
    }
}

impl PgConfig {
    pub fn validate(&self) -> rhenium_core::AppResult<()> {
        if self.database_url.trim().is_empty()
            || self.max_connections == 0
            || self.min_connections > self.max_connections
            || self.acquire_timeout_secs == 0
            || self.idle_timeout_secs == 0
            || self.max_lifetime_secs == 0
        {
            return Err(rhenium_core::AppError::internal(
                "invalid PostgreSQL pool configuration",
            ));
        }
        Ok(())
    }

    pub async fn connect(&self) -> rhenium_core::AppResult<PgPool> {
        self.validate()?;
        PgPoolOptions::new()
            .max_connections(self.max_connections)
            .min_connections(self.min_connections)
            .acquire_timeout(Duration::from_secs(self.acquire_timeout_secs))
            .idle_timeout(Duration::from_secs(self.idle_timeout_secs))
            .max_lifetime(Duration::from_secs(self.max_lifetime_secs))
            .connect(&self.database_url)
            .await
            .map_err(rhenium_core::AppError::internal)
    }
}

pub async fn ping(pool: &PgPool) -> rhenium_core::AppResult<()> {
    sqlx::query("SELECT 1")
        .execute(pool)
        .await
        .map_err(rhenium_core::AppError::internal)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::PgConfig;

    #[test]
    fn defaults_have_expected_pool_settings() {
        let config = PgConfig::default();
        assert_eq!(config.max_connections, 20);
        assert_eq!(config.min_connections, 2);
        assert_eq!(config.acquire_timeout_secs, 5);
        assert_eq!(config.idle_timeout_secs, 600);
        assert_eq!(config.max_lifetime_secs, 1800);
    }

    #[test]
    fn validates_pool_configuration() {
        let config = PgConfig {
            database_url: "postgres://localhost/test".to_owned(),
            ..PgConfig::default()
        };
        assert!(config.validate().is_ok());
        assert!(
            PgConfig {
                max_connections: 0,
                ..config.clone()
            }
            .validate()
            .is_err()
        );
        assert!(
            PgConfig {
                min_connections: 21,
                ..config.clone()
            }
            .validate()
            .is_err()
        );
        assert!(
            PgConfig {
                acquire_timeout_secs: 0,
                ..config.clone()
            }
            .validate()
            .is_err()
        );
        assert!(
            PgConfig {
                database_url: String::new(),
                ..config
            }
            .validate()
            .is_err()
        );
    }

    #[tokio::test]
    async fn unreachable_address_fails_fast() {
        let config = PgConfig {
            database_url: "postgres://nobody:nobody@127.0.0.1:1/unreachable".to_owned(),
            acquire_timeout_secs: 1,
            min_connections: 0,
            ..PgConfig::default()
        };
        assert!(config.connect().await.is_err());
    }
}
