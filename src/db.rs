use sqlx::sqlite::SqlitePool;
use anyhow::Result;

pub async fn run_migrations(pool: &SqlitePool) -> Result<()> {
    let table_exists: (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'products'")
            .fetch_one(pool)
            .await?;

    if table_exists.0 > 0 {
        let row_count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM products")
            .fetch_one(pool)
            .await?;
        if row_count.0 > 0 {
            tracing::info!("数据库已有数据（{} 行），跳过迁移", row_count.0);
            return Ok(());
        }
    }

    tracing::info!("执行数据库迁移...");
    let migration_sql = include_str!("../migrations/001_init.sql");

    let cleaned: String = migration_sql
        .lines()
        .filter(|line| {
            let t = line.trim();
            !t.starts_with("--") && !t.is_empty()
        })
        .collect::<Vec<_>>()
        .join("\n");

    let mut count = 0;
    for statement in cleaned.split(';') {
        let trimmed = statement.trim();
        if !trimmed.is_empty() {
            sqlx::query(trimmed).execute(pool).await?;
            count += 1;
        }
    }
    tracing::info!("数据库迁移完成（{} 条语句）", count);
    Ok(())
}
