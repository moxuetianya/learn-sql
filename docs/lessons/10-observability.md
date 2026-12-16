# 监控与运维：数据库可观测性

> **概念**：监控运维

## 关键指标

### 应用层指标

```rust
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

static QUERY_COUNT: AtomicU64 = AtomicU64::new(0);
static ERROR_COUNT: AtomicU64 = AtomicU64::new(0);

async fn instrumented_query(pool: &SqlitePool, sql: &str) -> sqlx::Result<Vec<sqlx::sqlite::SqliteRow>> {
    QUERY_COUNT.fetch_add(1, Ordering::Relaxed);
    let start = Instant::now();
    let result = sqlx::query(sql).fetch_all(pool).await;
    let elapsed = start.elapsed().as_millis();

    // 记录耗时分布（伪代码：接入 Prometheus histogram / Datadog distribution）
    record_histogram("sql.query.duration_ms", elapsed as f64);

    if result.is_err() {
        ERROR_COUNT.fetch_add(1, Ordering::Relaxed);
    }
    result
}
```

### 连接池监控

```rust
// 定期采集连接池状态
async fn collect_pool_metrics(pool: &SqlitePool) {
    let size = pool.size();
    let idle = pool.num_idle();
    let active = size - idle;
    tracing::info!(
        pool_size = size,
        pool_idle = idle,
        pool_active = active,
        "pool stats"
    );
}
```

## 健康检查端点

```rust
// GET /health
async fn health_check(State(pool): State<Arc<SqlitePool>>) -> Json<Value> {
    let db_ok = sqlx::query("SELECT 1").execute(&*pool).await.is_ok();

    Json(json!({
        "status": if db_ok { "healthy" } else { "unhealthy" },
        "database": if db_ok { "connected" } else { "disconnected" },
    }))
}
```

健康检查要区分两种语义：**liveness**（进程还活着吗）只需返回 200；**readiness**（能接流量吗）才需要真的查一次数据库。把两者混在一个端点里，数据库抖动会导致编排系统重启所有实例，反而放大故障。

> 本项目的 `/api/health` 会真实执行 `SELECT 1`，`/api/stats` 返回连接池状态与各表行数，`/api/config` 返回当前配置。可配合 Prometheus + Grafana 采集这些端点实现可视化监控。

## 日志

本项目使用 `tracing` + `tracing-subscriber` 的 `EnvFilter`，默认过滤器是 `learn_sql=info,tower_http=info`。通过 `RUST_LOG` 环境变量即可调整级别，例如：

```bash
RUST_LOG=learn_sql=debug,tower_http=info cargo run
```

注意 target 名是 `learn_sql`（Cargo 会把包名中的 `-` 转为 `_`）。配合 `tracing_subscriber::fmt().json()` 可以输出结构化日志供采集器解析；`AppConfig.tracing` 中的 `level` / `format` 字段目前只是展示，尚未接入过滤器。

## 备份策略

### SQLite 备份

```bash
# 在线备份（.backup 命令在连接中执行，不阻塞读写）
sqlite3 app.db ".backup 'backup_$(date +%Y%m%d_%H%M%S).db'"
```

```rust
// 从 Rust 代码触发备份：VACUUM INTO 会生成一个压缩整理过的副本
// 注意 VACUUM 语句不接受绑定参数，路径必须以字面量形式出现在 SQL 中
async fn backup_db(pool: &SqlitePool, backup_path: &str) -> anyhow::Result<()> {
    // 单引号转义；永远不要把用户输入直接拼进这里
    let escaped = backup_path.replace('\'', "''");
    sqlx::query(&format!("VACUUM INTO '{escaped}'")).execute(pool).await?;
    Ok(())
}
```

SQLite 的 WAL 模式下，直接 `cp app.db` 可能得到不一致的副本（还有 `-wal` / `-shm` 文件）；`.backup` 或 `VACUUM INTO` 才是安全的在线备份方式。

## 告警规则

| 条件 | 告警级别 | 动作 |
|------|----------|------|
| 连接池 idle=0 持续 5 分钟 | Warning | 考虑增加 max_connections |
| acquire_timeout 次数 > 0 | Critical | 连接池耗尽，立即扩容 |
| P95 查询耗时 > 500ms | Warning | 分析慢查询日志 |
| 连续 3 次健康检查失败 | Critical | 自动重启或切备库 |
| `database is locked` 频繁出现 | Warning | 检查长事务，考虑 `BEGIN IMMEDIATE` |

## 📝 本课练习

### 练习 1：查询连接池状态

对 SQLite 执行 `PRAGMA database_list`，查看当前连接打开的数据库文件（seq、name、file 三列，1 行）。这是最基础的运维查询。

> 💡 **提示**：PRAGMA database_list

<!--
validation: RowCount
expected_sql: PRAGMA database_list
-->

### 练习 2：检查数据库文件大小

SQLite 以固定大小的页存储数据，文件大小 = `page_count × page_size`。用表值函数 `pragma_page_count` / `pragma_page_size` 一次查出两个指标（2 行）。

> 💡 **提示**：SELECT page_count FROM pragma_page_count UNION ALL SELECT page_size FROM pragma_page_size

<!--
validation: RowCount
expected_sql: SELECT 'page_count' as metric, page_count as value FROM pragma_page_count UNION ALL SELECT 'page_size', page_size FROM pragma_page_size
-->

### 练习 3：慢查询模拟与耗时统计

写一个跨 orders + order_items 两张表的聚合查询，按月份汇总销售额，观察返回的 `execution_time_ms`。数据量很小时它依然很快，这正是"先测量再优化"的起点。

> 💡 **提示**：strftime('%Y-%m', order_date) + JOIN orders / order_items 两表 + GROUP BY

<!--
validation: Contains
expected_sql: SELECT strftime('%Y-%m', o.order_date) as month, SUM(oi.quantity * oi.unit_price) as revenue FROM orders o JOIN order_items oi ON o.id = oi.order_id GROUP BY month ORDER BY month
-->
