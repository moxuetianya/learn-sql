mod config;
mod db;
mod eval;
mod lessons;
mod models;
mod repo;
mod routes;

use crate::config::AppConfig;
use std::sync::Arc;
use sqlx::sqlite::SqlitePoolOptions;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let config = AppConfig::default();
    let server_config = config.clone();

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "learn_sql=info,tower_http=info".into()),
        )
        .init();

    tracing::info!("正在初始化数据库...");
    let pool = SqlitePoolOptions::new()
        .max_connections(config.database.max_connections)
        .min_connections(config.database.min_connections)
        .acquire_timeout(std::time::Duration::from_secs(config.database.acquire_timeout_secs))
        .idle_timeout(std::time::Duration::from_secs(config.database.idle_timeout_secs))
        .max_lifetime(std::time::Duration::from_secs(config.database.max_lifetime_secs))
        .connect_with(config.database.connect_options())
        .await?;

    db::run_migrations(&pool).await?;
    tracing::info!(
        "数据库初始化完成 (pool: max={}, min={})",
        config.database.max_connections,
        config.database.min_connections
    );

    let app = routes::create_router(pool, Arc::new(config));

    let addr = format!("{}:{}", server_config.server.host, server_config.server.port);
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!("SQL 学习平台已启动: http://{}", addr);

    axum::serve(listener, app).await?;

    Ok(())
}
