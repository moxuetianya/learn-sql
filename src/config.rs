use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct AppConfig {
    pub database: DatabaseConfig,
    pub server: ServerConfig,
    pub tracing: TracingConfig,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct DatabaseConfig {
    pub url: String,
    pub max_connections: u32,
    pub min_connections: u32,
    pub acquire_timeout_secs: u64,
    pub idle_timeout_secs: u64,
    pub max_lifetime_secs: u64,
    pub slow_query_threshold_ms: u64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ServerConfig {
    pub host: String,
    pub port: u16,
    pub graceful_shutdown_timeout_secs: u64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct TracingConfig {
    pub level: String,
    pub format: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            database: DatabaseConfig {
                url: "sqlite:learn-sql.db?mode=rwc".into(),
                max_connections: 10,
                min_connections: 2,
                acquire_timeout_secs: 30,
                idle_timeout_secs: 300,
                max_lifetime_secs: 3600,
                slow_query_threshold_ms: 100,
            },
            server: ServerConfig {
                host: "0.0.0.0".into(),
                port: 3000,
                graceful_shutdown_timeout_secs: 30,
            },
            tracing: TracingConfig {
                level: "info".into(),
                format: "json".into(),
            },
        }
    }
}

impl DatabaseConfig {
    pub fn connect_options(&self) -> sqlx::sqlite::SqliteConnectOptions {
        use sqlx::sqlite::SqliteConnectOptions;
        self.url
            .parse::<SqliteConnectOptions>()
            .unwrap_or_else(|_| SqliteConnectOptions::new())
            .journal_mode(sqlx::sqlite::SqliteJournalMode::Wal)
            .foreign_keys(true)
            .busy_timeout(Duration::from_secs(5))
    }

    pub fn pool_options(&self) -> sqlx::pool::PoolOptions<sqlx::Sqlite> {
        sqlx::pool::PoolOptions::<sqlx::Sqlite>::new()
            .max_connections(self.max_connections)
            .min_connections(self.min_connections)
            .acquire_timeout(Duration::from_secs(self.acquire_timeout_secs))
            .idle_timeout(Duration::from_secs(self.idle_timeout_secs))
            .max_lifetime(Duration::from_secs(self.max_lifetime_secs))
    }
}
