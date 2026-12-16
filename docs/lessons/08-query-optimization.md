# 查询优化：索引、EXPLAIN 与 N+1

> **概念**：性能优化

## 性能三件套

### 1. EXPLAIN 分析执行计划

```sql
EXPLAIN QUERY PLAN
SELECT * FROM orders WHERE customer_id = 3 AND status = 'completed';
```

```
QUERY PLAN
`--SCAN orders              ← 全表扫描！意味着每行都要读
```

建索引后再看：

```sql
CREATE INDEX idx_orders_customer ON orders(customer_id);
EXPLAIN QUERY PLAN
SELECT * FROM orders WHERE customer_id = 3 AND status = 'completed';
```

```
QUERY PLAN
`--SEARCH orders USING INDEX idx_orders_customer (customer_id=?)  ← 使用索引！
```

`SCAN` 不一定是坏事——表只有十几行时全表扫描比走索引更快，SQLite 的查询优化器会自己权衡。但在大表上看到 `SCAN` + `TEMP B-TREE FOR ORDER BY`（排序无法利用索引）就值得警惕。

### 2. N+1 问题

```rust
// ❌ N+1：循环中查询（100 个客户 = 101 次查询）
for customer in &customers {
    let orders = sqlx::query("SELECT * FROM orders WHERE customer_id = ?")
        .bind(customer.id)
        .fetch_all(&pool).await?;
}

// ✅ 批量查询（1 次）。注意：sqlx 不支持把 Vec 直接绑到 IN (?)，
//    要用 QueryBuilder 动态展开占位符
let mut qb = sqlx::QueryBuilder::new("SELECT * FROM orders WHERE customer_id IN (");
let mut sep = qb.separated(", ");
for id in &customer_ids {
    sep.push_bind(id);
}
sep.push_unseparated(")");

let orders = qb.build_query_as::<Order>()
    .fetch_all(&pool)
    .await?;
```

然后在内存里按 `customer_id` 分组，避免第二次循环查询。

### 3. 慢查询日志

```rust
use std::time::{Duration, Instant};

async fn with_slow_log(pool: &SqlitePool, sql: &str) -> anyhow::Result<Vec<sqlx::sqlite::SqliteRow>> {
    let start = Instant::now();
    let result = sqlx::query(sql).fetch_all(pool).await;
    let elapsed = start.elapsed();

    if elapsed > Duration::from_millis(100) {
        tracing::warn!(sql = %sql, ms = %elapsed.as_millis(), "slow query detected");
    }
    Ok(result?)
}
```

本项目的 `eval.rs` 已经为每条查询记录了 `execution_time_ms` 并返回给前端显示；`AppConfig.database.slow_query_threshold_ms` 预留了阈值（目前尚未接入告警），把它接到 `tracing::warn!` 是一个不错的练习。

## 索引策略

| 场景 | 索引类型 | 示例 |
|------|----------|------|
| 等值查询 + 范围查询 | 复合索引（等值列在前，范围列在后） | `(status, created_at)` |
| 全文搜索 | FTS5（SQLite）/ GIN（PG） | `CREATE VIRTUAL TABLE ... USING fts5` |
| 唯一约束 | UNIQUE 索引 | `CREATE UNIQUE INDEX idx_email ON users(email)` |
| 排序优化 | 按排序列建索引 | `ORDER BY created_at DESC` → 索引 `created_at` |
| 外键 | 手动建索引 | SQLite **不会**为外键列自动建索引，每个 FK 列都要自己建 |

索引不是免费的：每个索引都会拖慢 INSERT/UPDATE，并占用磁盘。只为真正出现在 `WHERE` / `JOIN ON` / `ORDER BY` 里的列建索引。

## 📝 本课练习

### 练习 1：分析查询计划

用 `EXPLAIN QUERY PLAN` 分析按城市查询客户的执行计划，观察输出中的 `SCAN customers`——`city` 列没有索引，所以是全表扫描。

> 💡 **提示**：EXPLAIN QUERY PLAN SELECT * FROM customers WHERE city = '北京'

<!--
validation: RowCount
expected_sql: EXPLAIN QUERY PLAN SELECT * FROM customers WHERE city = '北京'
-->

### 练习 2：为外键列建索引

为 `orders.customer_id` 创建索引 `idx_orders_cid`。这个列在 JOIN 时频繁使用，而 SQLite 不会为外键列自动建索引。使用 `IF NOT EXISTS` 保证可重复执行。

> 💡 **提示**：CREATE INDEX IF NOT EXISTS idx_orders_cid ON orders(customer_id)

<!--
validation: RowCount
expected_sql: CREATE INDEX IF NOT EXISTS idx_orders_cid ON orders(customer_id)
-->

### 练习 3：找到最高效的查询方式

查询状态为 `completed` 的订单的执行计划。第 3 课已为 `orders.status` 建过索引，所以这次应该看到 `SEARCH ... USING INDEX idx_orders_status` 而不是 `SCAN`。可以在「自由探索」里用 `DROP INDEX idx_orders_status` 再对比一次。

> 💡 **提示**：EXPLAIN QUERY PLAN SELECT * FROM orders WHERE status = 'completed'

<!--
validation: RowCount
expected_sql: EXPLAIN QUERY PLAN SELECT * FROM orders WHERE status = 'completed'
-->
