# 连接池：数据库与 Axum 的桥梁

> **概念**：连接池

## 为什么需要连接池？

每次 SQL 查询都建立新连接的开销很大：客户端-服务器数据库要经历 TCP 握手 + 认证 + 协商；SQLite 虽然没有网络往返，但打开文件、读取 schema、初始化页缓存同样不便宜。连接池预先建立一批连接供复用，把这部分开销降到近乎 0。

对 SQLite 还有一层意义：**写操作是串行的**，多个连接同时写会得到 `SQLITE_BUSY`。"连接池 + `busy_timeout` + WAL 模式"是让 Axum 的多个请求安全共享同一个数据库文件的标准组合。

## sqlx::Pool 的 Axum 集成模式

```rust
use sqlx::sqlite::{SqlitePool, SqlitePoolOptions};
use std::sync::Arc;
use axum::extract::State;

// 1. 创建池（启动时执行一次）
let pool = SqlitePoolOptions::new()
    .max_connections(10)       // 最大连接数
    .min_connections(2)        // 保持最少空闲连接
    .acquire_timeout(Duration::from_secs(30))
    .idle_timeout(Duration::from_secs(300))
    .max_lifetime(Duration::from_secs(3600))
    .connect("sqlite:app.db?mode=rwc")
    .await?;

// 2. 注入 Axum State
let app = Router::new()
    .route("/api/products", get(list_products))
    .with_state(Arc::new(AppState { pool }));

// 3. Handler 中提取
async fn list_products(
    State(state): State<Arc<AppState>>,
) -> Json<Vec<Product>> {
    let rows = sqlx::query_as!(Product, "SELECT * FROM products")
        .fetch_all(&state.pool)
        .await
        .unwrap();
    Json(rows)
}
```

`SqlitePool` 内部已经是一个 `Arc<Pool<Sqlite>>`，clone 的代价只是一次引用计数，所以把它放进 `State` 不需要再包一层 `Arc`。

## 核心参数调优

| 参数 | 建议值 | 说明 |
|------|--------|------|
| `max_connections` | CPU核数 × 2~4 | 过大浪费内存，过小阻塞；SQLite 一般 5~10 足够 |
| `min_connections` | 2~4 | 预热连接，避免冷启动延迟 |
| `acquire_timeout` | 30s | 超时即失败，不要无限等 |
| `idle_timeout` | 300s | 超过此空闲时间回收连接 |
| `max_lifetime` | 60min | 防止数据库侧超时断开 |

本项目把这些值集中在 `AppConfig::default()`（`src/config.rs`），并通过 `DatabaseConfig::connect_options()` 统一设置 `journal_mode(Wal)`、`foreign_keys(true)` 和 `busy_timeout(5s)`。注意 **`PRAGMA foreign_keys` 在 SQLite 中是按连接生效的**，所以必须写在 `connect_options` 里让池中每个连接都开启，而不是启动时对某一个连接执行一次。

## 监控连接池

```rust
let pool_size = pool.size();
let idle = pool.num_idle();
let active = pool_size - idle;
tracing::info!(pool_size, idle, active, "pool stats");
```

> 本项目的 `/api/stats` 端点实时展示连接池状态与各表行数，`/api/health` 检查数据库连通性。试试 `curl http://localhost:3000/api/stats`。

## 📝 本课练习

### 练习 1：查询数据库表统计信息

查询每个表的**行数**（列出表名和行数），用于验证数据是否正确初始化。这正是 `/api/stats` 里 `table_row_counts` 字段背后的查询。

> 💡 **提示**：用 UNION ALL 连接多个 SELECT COUNT(*) 查询。

<!--
validation: Contains
expected_sql: SELECT 'products' as tbl, COUNT(*) FROM products UNION ALL SELECT 'customers', COUNT(*) FROM customers UNION ALL SELECT 'orders', COUNT(*) FROM orders UNION ALL SELECT 'order_items', COUNT(*) FROM order_items UNION ALL SELECT 'categories', COUNT(*) FROM categories
-->

### 练习 2：全表扫描体验（LIKE 查询）

写一个会触发**全表扫描**的查询：统计所有名称包含字母 `o` 的商品数量。`LIKE '%...%'` 无法利用普通索引，在返回的 `execution_time_ms` 里观察耗时。

> 💡 **提示**：查询所有名称包含 '%o%' 的商品 —— 这会触发全表扫描。

<!--
validation: RowCount
expected_sql: SELECT COUNT(*) FROM products WHERE name LIKE '%o%'
-->

### 练习 3：外键约束检查

通过 `PRAGMA foreign_keys` 检查当前连接的外键功能是否开启（应返回 1）。以此确认 `src/config.rs` 中的连接参数配置正确。

> 💡 **提示**：PRAGMA foreign_keys;

<!--
validation: RowCount
expected_sql: PRAGMA foreign_keys
-->
