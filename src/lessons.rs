use crate::models::{Exercise, Lesson, LessonSummary, ValidationType};

pub fn all_lessons() -> Vec<Lesson> {
    vec![
        // ==================== 第1课 ====================
        Lesson {
            id: 1,
            title: "连接池：数据库与 Axum 的桥梁".into(),
            concept: "连接池".into(),
            content: r##"## 为什么需要连接池？

每次 SQL 查询都建立新连接的开销很大（TCP 握手 + 认证 + 协商）。连接池预先建立一批连接供复用，
将 100ms 的连接开销降到近乎 0。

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

## 核心参数调优

| 参数 | 建议值 | 说明 |
|------|--------|------|
| `max_connections` | CPU核数 × 2~4 | 过大浪费内存，过小阻塞 |
| `min_connections` | 2~4 | 预热连接，避免冷启动延迟 |
| `acquire_timeout` | 30s | 超时即失败，不要无限等 |
| `idle_timeout` | 300s | 超过此空闲时间回收连接 |
| `max_lifetime` | 60min | 防止数据库侧超时断开 |

## 监控连接池

```rust
let pool_size = pool.size();
let idle = pool.num_idle();
let active = pool_size - idle;
tracing::info!(pool_size, idle, active, "pool stats");
```

> 本项目的 `/api/stats` 端点实时展示连接池状态，`/api/health` 检查数据库连通性。
"##.into(),
            exercises: vec![
                Exercise {
                    id: 1,
                    title: "查询数据库表统计信息".into(),
                    instruction: "查询每个表的**行数**（列出表名和行数），用于验证数据是否正确初始化。".into(),
                    hint: "用 UNION ALL 连接多个 SELECT COUNT(*) 查询。".into(),
                    expected_sql: "SELECT 'products' as tbl, COUNT(*) FROM products UNION ALL SELECT 'customers', COUNT(*) FROM customers UNION ALL SELECT 'orders', COUNT(*) FROM orders UNION ALL SELECT 'order_items', COUNT(*) FROM order_items UNION ALL SELECT 'categories', COUNT(*) FROM categories".into(),
                    validation: ValidationType::Contains,
                },
                Exercise {
                    id: 2,
                    title: "连接池压力测试查询".into(),
                    instruction: "写一个耗时查询（sleep），模拟在连接池高负载下的行为。用 SQL 的 `LIKE` 做一次全表扫描，观察执行时间。".into(),
                    hint: "查询所有名称包含'%o%'的商品 —— 这会触发全表扫描。".into(),
                    expected_sql: "SELECT COUNT(*) FROM products WHERE name LIKE '%o%'".into(),
                    validation: ValidationType::RowCount,
                },
                Exercise {
                    id: 3,
                    title: "外键约束检查".into(),
                    instruction: "通过 `PRAGMA foreign_keys` 检查外键功能是否开启。确认数据库的连接参数配置是否正确。".into(),
                    hint: "PRAGMA foreign_keys;".into(),
                    expected_sql: "PRAGMA foreign_keys".into(),
                    validation: ValidationType::RowCount,
                },
            ],
        },

        // ==================== 第2课 ====================
        Lesson {
            id: 2,
            title: "Repository 模式：隔离数据访问逻辑".into(),
            concept: "Repository".into(),
            content: r##"## 为什么需要 Repository 层？

直接在 handler 里写 SQL 会导致：
- 业务逻辑和 SQL 耦合，测试困难
- 相同查询散落各处，难以统一修改
- 无法做单元测试（必须连真实数据库）

## 标准 Repository 设计

```rust
// 1. 定义 Trait（接口，方便 mock）
#[async_trait]
pub trait ProductRepo: Send + Sync {
    async fn list_paginated(
        &self, page: u32, per_page: u32
    ) -> Result<(Vec<Product>, i64), sqlx::Error>;

    async fn find_by_id(&self, id: i64) -> Result<Option<Product>, sqlx::Error>;

    async fn search(
        &self, keyword: &str, min: Option<f64>, max: Option<f64>
    ) -> Result<Vec<Product>, sqlx::Error>;
}

// 2. 实现（注入 pool）
pub struct ProductRepoImpl {
    pool: Arc<SqlitePool>,
}

impl ProductRepoImpl {
    pub fn new(pool: Arc<SqlitePool>) -> Self { Self { pool } }
}

#[async_trait]
impl ProductRepo for ProductRepoImpl {
    async fn list_paginated(
        &self, page: u32, per_page: u32
    ) -> Result<(Vec<Product>, i64), sqlx::Error> {
        let offset = ((page - 1) * per_page) as i64;
        let total: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM products")
            .fetch_one(&*self.pool).await?;
        let rows = sqlx::query_as::<_, Product>(
            "SELECT * FROM products ORDER BY id LIMIT ? OFFSET ?"
        )
        .bind(per_page as i64).bind(offset)
        .fetch_all(&*self.pool).await?;
        Ok((rows, total.0))
    }
    // ...
}

// 3. Handler 中使用
async fn list_products(
    State(repo): State<Arc<dyn ProductRepo>>,
    Query(params): Query<PaginationParams>,
) -> Json<PaginatedResponse<Product>> {
    let (items, total) = repo.list_paginated(params.page, params.per_page).await?;
    Json(PaginatedResponse { items, total, page: params.page })
}
```

## 目录结构约定

```
src/
├── db/
│   ├── mod.rs         # 连接池创建
│   ├── migrations/    # SQL 迁移文件
│   └── models.rs      # 数据模型 (FromRow)
├── repo/
│   ├── mod.rs         # re-export
│   ├── product.rs     # ProductRepo 接口 + 实现
│   ├── order.rs       # OrderRepo 接口 + 实现
│   └── customer.rs    # CustomerRepo 接口 + 实现
└── handler/
    ├── product.rs     # Axum handler（调用 repo）
    └── order.rs
```

> 本项目 `src/repo.rs` 中有完整的 `ProductRepo` 和 `CustomerRepo` 示例代码。
"##.into(),
            exercises: vec![
                Exercise {
                    id: 1,
                    title: "分页查询实现".into(),
                    instruction: "写一条 SQL，查询 `products` 表的第 2 页数据（每页 5 条），按 ID 升序。这就是 Repository 中 `list_paginated` 的核心 SQL。".into(),
                    hint: "LIMIT 5 OFFSET 5".into(),
                    expected_sql: "SELECT * FROM products ORDER BY id LIMIT 5 OFFSET 5".into(),
                    validation: ValidationType::Contains,
                },
                Exercise {
                    id: 2,
                    title: "参数化搜索".into(),
                    instruction: "查询名称中包含 `'o'` 且价格在 100 到 5000 之间的商品。对应 Repository 的 `search` 方法。".into(),
                    hint: "WHERE name LIKE '%o%' AND price BETWEEN 100 AND 5000".into(),
                    expected_sql: "SELECT * FROM products WHERE name LIKE '%o%' AND price BETWEEN 100 AND 5000 ORDER BY price".into(),
                    validation: ValidationType::Contains,
                },
                Exercise {
                    id: 3,
                    title: "聚合统计查询".into(),
                    instruction: "按类别统计：显示类别名、商品数量、平均价格、总库存。对应 `stats_by_category` 方法。".into(),
                    hint: "LEFT JOIN categories + GROUP BY + AVG/SUM/COUNT".into(),
                    expected_sql: "SELECT c.name, COUNT(p.id), ROUND(AVG(p.price),2), SUM(p.stock) FROM categories c LEFT JOIN products p ON c.id = p.category_id GROUP BY c.id ORDER BY c.id".into(),
                    validation: ValidationType::Contains,
                },
            ],
        },

        // ==================== 第3课 ====================
        Lesson {
            id: 3,
            title: "迁移管理：让 Schema 可追溯、可回滚".into(),
            concept: "Migrations".into(),
            content: r##"## 迁移是什么？

迁移是一系列 SQL 变更脚本，按顺序应用到数据库。类似 Git 对代码版本管理，
迁移对数据库 Schema 进行版本管理。

## 迁移文件命名规范

```
migrations/
├── 20240101000000_create_users.sql       # 创建用户表
├── 20240101000001_create_products.sql    # 创建商品表
├── 20240115000000_add_email_index.sql    # 添加邮箱索引
└── 20240201000000_add_deleted_at.sql     # 软删除字段
```

**命名规则：** `{YYYYMMDD}{HHmmss}_{description}.sql`

## sqlx migrate 工作流

```bash
# 创建迁移文件
sqlx migrate add create_users

# 运行迁移（正向）
sqlx migrate run --database-url sqlite:app.db

# 回滚迁移（反向）
sqlx migrate revert --database-url sqlite:app.db

# 查看状态
sqlx migrate info --database-url sqlite:app.db
```

sqlx 会在数据库中创建 `_sqlx_migrations` 表，记录已应用的迁移：

```sql
CREATE TABLE _sqlx_migrations (
    version BIGINT PRIMARY KEY,
    description TEXT NOT NULL,
    installed_on TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
    success BOOLEAN NOT NULL,
    checksum BLOB NOT NULL,
    execution_time BIGINT NOT NULL
);
```

## CI/CD 集成

```yaml
# GitHub Actions
- name: Run migrations
  run: |
    cargo install sqlx-cli
    sqlx migrate run --database-url ${{ secrets.DATABASE_URL }}
```

## 迁移编写原则

1. **每条迁移做一件事** — 一个文件只改一个表或一个字段
2. **幂等性** — `CREATE TABLE IF NOT EXISTS`、`ADD COLUMN IF NOT EXISTS`
3. **反向迁移** — 为每个 `up` 准备 `down`（sqlx 用同文件的 `-- migrate:down` 注释）
4. **避免破坏性变更** — 先加新列，验证后再删旧列（expand-contract 模式）
5. **迁移中不写业务数据** — 迁移只改 Schema，初始数据用 seed 脚本
"##.into(),
            exercises: vec![
                Exercise {
                    id: 1,
                    title: "添加字段的迁移".into(),
                    instruction: "查询 `sqlite_master` 了解当前所有表的 Schema 结构。这是迁移前检视现状的第一步。".into(),
                    hint: "SELECT name, sql FROM sqlite_master WHERE type='table' ORDER BY name".into(),
                    expected_sql: "SELECT name, sql FROM sqlite_master WHERE type = 'table' ORDER BY name".into(),
                    validation: ValidationType::RowCount,
                },
                Exercise {
                    id: 2,
                    title: "添加索引的迁移".into(),
                    instruction: "为 `orders` 表的 `status` 列创建一个索引，加速按状态查询订单。".into(),
                    hint: "CREATE INDEX IF NOT EXISTS idx_orders_status ON orders(status)".into(),
                    expected_sql: "CREATE INDEX IF NOT EXISTS idx_orders_status ON orders(status)".into(),
                    validation: ValidationType::RowCount,
                },
                Exercise {
                    id: 3,
                    title: "存在性检查".into(),
                    instruction: "查询 `sqlite_master` 验证上面创建的索引是否存在。".into(),
                    hint: "WHERE type='index' AND name='idx_orders_status'".into(),
                    expected_sql: "SELECT * FROM sqlite_master WHERE type = 'index' AND name = 'idx_orders_status'".into(),
                    validation: ValidationType::RowCount,
                },
            ],
        },

        // ==================== 第4课 ====================
        Lesson {
            id: 4,
            title: "类型安全：sqlx 编译期校验与 FromRow".into(),
            concept: "类型安全".into(),
            content: r##"## 三种查询方式对比

```rust
// ❌ 方式1：完全动态（无编译期检查）
let rows = sqlx::query("SELECT * FROM products WHERE id = ?")
    .bind(id).fetch_optional(&pool).await?;
let name: String = rows[0].get(1);  // 运行时才报错

// ✅ 方式2：query_as + FromRow（运行时类型映射）
#[derive(FromRow)]
struct Product { id: i64, name: String, price: f64 }

let product = sqlx::query_as::<_, Product>(
    "SELECT id, name, price FROM products WHERE id = ?"
).bind(id).fetch_optional(&pool).await?;

// ✅✅ 方式3：query_as! 宏（编译期验证 SQL 语法 + 列匹配）
let product = sqlx::query_as!(Product,
    "SELECT id, name, price FROM products WHERE id = ?",
    id
).fetch_optional(&pool).await?;
// 编译时就会报错如果列名不匹配！
```

## query_as! 的原理与代价

`query_as!` 在编译时需要连接一个**真实的数据库**来完成类型检查。
这意味着：
- CI 环境中需要启动一个临时数据库
- 或者使用 `sqlx offline mode`（预先导出 schema 到 `.sqlx/` 目录）

```bash
# 准备离线数据
cargo sqlx prepare --database-url sqlite:app.db

# 产生 .sqlx/query-{hash}.json 文件，提交到 Git
# 之后 CI 无需数据库即可编译
```

## NULL 处理

```rust
// 数据库中 order 可能没有完成时间
#[derive(FromRow)]
struct Order {
    id: i64,
    completed_at: Option<String>,  // NULL => None
    status: String,                // NOT NULL 列可用非 Option
}
```

## 项目规范

- 数据模型放 `src/db/models.rs`，带 `FromRow` derive
- 用 `query_as` 而非裸 `query`，至少有运行时类型保护
- 新项目优先用 `query_as!`，老项目逐步迁移
- Repo 层返回 Model，Handler 层转为 DTO（避免暴露数据库细节）
"##.into(),
            exercises: vec![
                Exercise {
                    id: 1,
                    title: "指定列查询（模拟 FromRow 行为）".into(),
                    instruction: "只查询商品的 `id`、`name`、`price` 三列（不要用 SELECT *），精确指定需要的列。".into(),
                    hint: "SELECT id, name, price FROM products ORDER BY id LIMIT 5".into(),
                    expected_sql: "SELECT id, name, price FROM products ORDER BY id LIMIT 5".into(),
                    validation: ValidationType::Contains,
                },
                Exercise {
                    id: 2,
                    title: "NULL 值处理".into(),
                    instruction: "查询所有客户及其订单ID（LEFT JOIN），观察没有订单的客户对应的订单ID是什么。".into(),
                    hint: "LEFT JOIN，没订单的 order_id 会是 NULL".into(),
                    expected_sql: "SELECT c.name, o.id FROM customers c LEFT JOIN orders o ON c.id = o.customer_id ORDER BY c.id".into(),
                    validation: ValidationType::Contains,
                },
                Exercise {
                    id: 3,
                    title: "类型边界测试".into(),
                    instruction: "查询价格最高的3个商品，显示名称和价格。验证数值类型的排序是否正确。".into(),
                    hint: "ORDER BY price DESC LIMIT 3".into(),
                    expected_sql: "SELECT name, price FROM products ORDER BY price DESC LIMIT 3".into(),
                    validation: ValidationType::Contains,
                },
            ],
        },

        // ==================== 第5课 ====================
        Lesson {
            id: 5,
            title: "事务：保证数据一致性的基石".into(),
            concept: "事务".into(),
            content: r##"## 事务的核心：ACID

- **原子性 (Atomicity)**：要么全做，要么全不做
- **一致性 (Consistency)**：事务前后数据满足所有约束
- **隔离性 (Isolation)**：并发事务之间不互相干扰
- **持久性 (Durability)**：提交后数据不会丢失

## Axum 中的事务使用模式

```rust
// 模式1：手动事务（精确控制）
async fn transfer(pool: &SqlitePool, from: i64, to: i64, amount: f64) -> Result<()> {
    let mut tx = pool.begin().await?;

    // 扣款
    let affected = sqlx::query(
        "UPDATE accounts SET balance = balance - ? WHERE id = ? AND balance >= ?"
    )
    .bind(amount).bind(from).bind(amount)
    .execute(&mut *tx).await?;

    if affected.rows_affected() == 0 {
        tx.rollback().await?;   // 余额不足，回滚
        return Err(anyhow!("insufficient balance"));
    }

    // 入账
    sqlx::query("UPDATE accounts SET balance = balance + ? WHERE id = ?")
        .bind(amount).bind(to)
        .execute(&mut *tx).await?;

    tx.commit().await?;         // 全部成功，提交
    Ok(())
}

// 模式2：封装事务 helper
async fn run_in_transaction<F, T>(
    pool: &SqlitePool,
    f: F,
) -> Result<T>
where
    F: AsyncFnOnce(&mut Transaction<Sqlite>) -> Result<T>,
{
    let mut tx = pool.begin().await?;
    match f(&mut tx).await {
        Ok(result) => { tx.commit().await?; Ok(result) }
        Err(e) => { tx.rollback().await?; Err(e) }
    }
}

// 使用
run_in_transaction(&pool, |tx| Box::pin(async move {
    create_order(tx, customer_id).await?;
    update_inventory(tx, order_items).await?;
    Ok(())
})).await?;
```

## 事务关键参数

```rust
// SQLite 事务模式
pool.begin().await?;                      // DEFERRED（默认）
pool.begin_with_config(Deferred).await?;  // 同上，写时才开始锁
pool.begin_with_config(Immediate).await?; // 立即获取写锁
pool.begin_with_config(Exclusive).await?; // 独占锁（最严格）
```

## 常见陷阱

1. **忘记 rollback** — 异常路径一定要 rollback，否则连接泄漏
2. **事务太大** — 长事务会阻塞其他连接，尽量拆分
3. **写后忘了 commit** — drop 时自动 rollback，数据丢失
4. **混合读写未加锁** — 高频并发下用 `Immediate` 模式避免死锁
"##.into(),
            exercises: vec![
                Exercise {
                    id: 1,
                    title: "事务模拟：库存扣减".into(),
                    instruction: "写两条 UPDATE：① 减 product id=4 的库存 3 件；② 减 product id=3 的库存 1 件。用 `BEGIN; ... COMMIT;` 包裹，模拟事务中的批量更新。".into(),
                    hint: "BEGIN; UPDATE ...; UPDATE ...; COMMIT; SELECT * FROM products WHERE id IN (3,4);".into(),
                    expected_sql: "SELECT id, stock FROM products WHERE id IN (3, 4) ORDER BY id".into(),
                    validation: ValidationType::RowCount,
                },
                Exercise {
                    id: 2,
                    title: "事务失败场景".into(),
                    instruction: "尝试将某个商品的库存设为负数（如 -99），它应该失败（CHECK 约束阻止）。查询该商品验证库存未变。".into(),
                    hint: "先创建一个约束: CREATE TABLE test(x INTEGER CHECK(x>=0)); INSERT INTO test VALUES(-1);".into(),
                    expected_sql: "SELECT id, stock FROM products WHERE stock < 0".into(),
                    validation: ValidationType::RowCount,
                },
                Exercise {
                    id: 3,
                    title: "找出订单总金额最高的客户".into(),
                    instruction: "对已完成的订单，按客户汇总消费金额，降序排列。生产环境中这通常需要在事务中读取以保证一致性。".into(),
                    hint: "JOIN orders + order_items, WHERE status='completed', GROUP BY customer".into(),
                    expected_sql: "SELECT c.name, SUM(oi.quantity * oi.unit_price) as total FROM customers c JOIN orders o ON c.id = o.customer_id JOIN order_items oi ON o.id = oi.order_id WHERE o.status = 'completed' GROUP BY c.id ORDER BY total DESC".into(),
                    validation: ValidationType::Contains,
                },
            ],
        },

        // ==================== 第6课 ====================
        Lesson {
            id: 6,
            title: "错误处理：从 sqlx::Error 到 HTTP 响应".into(),
            concept: "错误处理".into(),
            content: r##"## 错误分层

```
sqlx::Error  →  RepoError  →  AppError  →  HTTP Response
  (数据库)      (数据层)       (业务层)      (API 层)
```

## 定义应用错误类型

```rust
use thiserror::Error;

#[derive(Error, Debug)]
pub enum AppError {
    #[error("not found: {0}")]
    NotFound(String),

    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),

    #[error("duplicate: {0}")]
    Duplicate(String),

    #[error("validation: {0}")]
    Validation(String),
}

// 转换为 HTTP 响应
impl axum::response::IntoResponse for AppError {
    fn into_response(self) -> axum::response::Response {
        let (status, message) = match &self {
            AppError::NotFound(_) => (StatusCode::NOT_FOUND, self.to_string()),
            AppError::Database(e) => {
                tracing::error!(%e, "database error");
                (StatusCode::INTERNAL_SERVER_ERROR, "internal error".into())
            }
            AppError::Duplicate(_) => (StatusCode::CONFLICT, self.to_string()),
            AppError::Validation(_) => (StatusCode::BAD_REQUEST, self.to_string()),
        };
        (status, Json(json!({ "error": message }))).into_response()
    }
}
```

## Repo 层的错误处理

```rust
impl ProductRepoImpl {
    async fn find_by_id(&self, id: i64) -> Result<Product, AppError> {
        sqlx::query_as::<_, Product>("SELECT * FROM products WHERE id = ?")
            .bind(id)
            .fetch_optional(&*self.pool)  // 不存在的行返回 None
            .await?
            .ok_or(AppError::NotFound(format!("product {id}")))
    }
}
```

## 重试策略（针对瞬时故障）

```rust
use std::time::Duration;

async fn with_retry<F, T>(f: F, max: u32) -> Result<T>
where
    F: AsyncFn() -> Result<T>,
{
    for attempt in 1..=max {
        match f().await {
            Ok(v) => return Ok(v),
            Err(e) if attempt < max => {
                tokio::time::sleep(Duration::from_millis(2u64.pow(attempt) * 100)).await;
            }
            Err(e) => return Err(e),
        }
    }
    unreachable!()
}
```

## 常见 sqlx::Error 变体

| 错误 | 含义 | 处理 |
|------|------|------|
| `RowNotFound` | query_as 无匹配 | → NotFound |
| `ColumnNotFound` | 列名不存在 | → 编译期就该发现 |
| `PoolTimedOut` | 获取连接超时 | → 增加 max_connections |
| `Database` | 数据库返回错误 | → 按 code 细分 |
| `Io` | 网络/磁盘错误 | → 重试 |
"##.into(),
            exercises: vec![
                Exercise {
                    id: 1,
                    title: "模拟 RowNotFound".into(),
                    instruction: "查询 id=99999 的商品（不存在），观察返回了什么。在生产代码中，这应映射为 HTTP 404。".into(),
                    hint: "SELECT * FROM products WHERE id = 99999".into(),
                    expected_sql: "SELECT * FROM products WHERE id = 99999".into(),
                    validation: ValidationType::RowCount,
                },
                Exercise {
                    id: 2,
                    title: "唯一约束冲突".into(),
                    instruction: "尝试插入一个 email 已存在的客户（duplicate），看看错误信息。".into(),
                    hint: "INSERT INTO customers (name, email, city) VALUES ('test', 'zhangsan@example.com', 'test')".into(),
                    expected_sql: "SELECT COUNT(*) as c FROM customers WHERE email = 'zhangsan@example.com'".into(),
                    validation: ValidationType::RowCount,
                },
                Exercise {
                    id: 3,
                    title: "外键约束检查".into(),
                    instruction: "尝试插入一条引用不存在的 order_id 的 order_items，确认外键约束有效。".into(),
                    hint: "INSERT INTO order_items (order_id, product_id, quantity, unit_price) VALUES (999, 1, 1, 10)".into(),
                    expected_sql: "SELECT COUNT(*) as c FROM order_items WHERE order_id = 999".into(),
                    validation: ValidationType::RowCount,
                },
            ],
        },

        // ==================== 第7课 ====================
        Lesson {
            id: 7,
            title: "测试策略：可复现的数据库测试".into(),
            concept: "测试".into(),
            content: r##"## 数据库测试的挑战

- **隔离性**：测试之间不能互相影响
- **可重复性**：每次运行结果必须一致
- **速度**：测试要快才能频繁运行

## 方案1：内存 SQLite（推荐单元测试用）

```rust
#[tokio::test]
async fn test_create_product() {
    // 每个测试独立的内存数据库
    let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();

    // 建表
    sqlx::query("CREATE TABLE products (id INTEGER PRIMARY KEY, name TEXT, price REAL)")
        .execute(&pool).await.unwrap();

    // 测试
    sqlx::query("INSERT INTO products (name, price) VALUES ('test', 9.99)")
        .execute(&pool).await.unwrap();

    let row: (String, f64) = sqlx::query_as(
        "SELECT name, price FROM products WHERE name = 'test'"
    ).fetch_one(&pool).await.unwrap();

    assert_eq!(row.0, "test");
    assert_eq!(row.1, 9.99);
}
```

## 方案2：真实数据库 + 事务回滚（集成测试）

```rust
#[tokio::test]
async fn test_with_real_db() {
    let pool = SqlitePool::connect("sqlite:test.db").await.unwrap();

    // 开启事务，测试结束时回滚
    let mut tx = pool.begin().await.unwrap();
    seed_test_data(&mut tx).await.unwrap();

    // 运行测试 ...
    let result = some_business_logic(&mut tx).await.unwrap();
    assert!(result.is_ok());

    // 不 commit → 自动回滚，数据库恢复原状
}
```

## 方案3：sqlx::test 宏（需要 sqlx-macros feature）

```rust
#[sqlx::test]
async fn test_users(pool: SqlitePool) {
    // sqlx 自动创建数据库、运行迁移、注入 pool
    let repo = UserRepo::new(pool);
    let user = repo.create("alice", "alice@test.com").await.unwrap();
    assert_eq!(user.name, "alice");
}
```

## Mock Repo 用于 Handler 测试

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use mockall::predicate::*;
    use mockall::*;

    mock! {
        ProductRepo {}
        #[async_trait]
        impl ProductRepo for ProductRepo {
            async fn find_by_id(&self, id: i64) -> Result<Option<Product>, sqlx::Error>;
        }
    }

    #[tokio::test]
    async fn test_handler_returns_404() {
        let mut mock = MockProductRepo::new();
        mock.expect_find_by_id()
            .with(eq(999))
            .returning(|_| Ok(None));

        let app = create_router(Arc::new(mock));
        let resp = app
            .oneshot(Request::get("/products/999").body(Body::empty()).unwrap())
            .await.unwrap();
        assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    }
}
```
"##.into(),
            exercises: vec![
                Exercise {
                    id: 1,
                    title: "创建测试数据".into(),
                    instruction: "INSERT 一条新客户记录，然后 SELECT 验证它存在。这是测试中最常见的 setup-verify 模式。".into(),
                    hint: "INSERT INTO customers (name, email, city) VALUES ('test', 'test@test.com', 'test'); SELECT ...".into(),
                    expected_sql: "SELECT name, email FROM customers WHERE email = 'test@test.com'".into(),
                    validation: ValidationType::RowCount,
                },
                Exercise {
                    id: 2,
                    title: "测试数据清理".into(),
                    instruction: "删除刚才插入的测试客户（email='test@test.com'），并确认删除成功。".into(),
                    hint: "DELETE FROM customers WHERE email = 'test@test.com'; SELECT ...".into(),
                    expected_sql: "SELECT COUNT(*) as c FROM customers WHERE email = 'test@test.com'".into(),
                    validation: ValidationType::RowCount,
                },
                Exercise {
                    id: 3,
                    title: "数据完整性验证".into(),
                    instruction: "验证 order_items 中的每条记录都引用了有效的 orders 和 products。这相当于集成测试中的 referential integrity check。".into(),
                    hint: "LEFT JOIN 查找孤儿记录：WHERE o.id IS NULL OR p.id IS NULL".into(),
                    expected_sql: "SELECT oi.id FROM order_items oi LEFT JOIN orders o ON oi.order_id = o.id LEFT JOIN products p ON oi.product_id = p.id WHERE o.id IS NULL OR p.id IS NULL".into(),
                    validation: ValidationType::RowCount,
                },
            ],
        },

        // ==================== 第8课 ====================
        Lesson {
            id: 8,
            title: "查询优化：索引、EXPLAIN 与 N+1".into(),
            concept: "性能优化".into(),
            content: r##"## 性能三件套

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

### 2. N+1 问题

```rust
// ❌ N+1：循环中查询（100个客户 = 101次查询）
for customer in customers {
    let orders = sqlx::query("SELECT * FROM orders WHERE customer_id = ?")
        .bind(customer.id)
        .fetch_all(&pool).await?;
}

// ✅ 批量查询（1次查询）
let order_map = sqlx::query_as::<_, Order>("SELECT * FROM orders WHERE customer_id IN (?)")
    .bind(&customer_ids)
    .fetch_all(&pool).await?;
```

### 3. 慢查询日志

```rust
use std::time::Instant;

async fn with_slow_log(pool: &Pool, sql: &str) -> Result<Vec<Row>> {
    let start = Instant::now();
    let result = sqlx::query(sql).fetch_all(pool).await;
    let elapsed = start.elapsed();

    if elapsed > Duration::from_millis(100) {
        tracing::warn!(
            sql = %sql,
            ms = %elapsed.as_millis(),
            "slow query detected"
        );
    }
    result
}
```

## 索引策略

| 场景 | 索引类型 | 示例 |
|------|----------|------|
| 等值查询 + 范围查询 | 复合索引（等值列在前） | `(status, created_at)` |
| 全文搜索 | FTS5（SQLite）/ GIN（PG） | `CREATE VIRTUAL TABLE ... USING fts5` |
| 唯一约束 | UNIQUE 索引 | `CREATE UNIQUE INDEX idx_email ON users(email)` |
| 排序优化 | 按排序列建索引 | `ORDER BY created_at DESC` → 索引 `created_at` |
| 外键 | 自动建议索引 | 每个 FK 列都要有索引（SQLite 不自动建） |

> 本课程数据库所有外键列都建议手动索引。用 `/api/query` 的 `EXPLAIN QUERY PLAN` 可以自行测试。
"##.into(),
            exercises: vec![
                Exercise {
                    id: 1,
                    title: "分析查询计划".into(),
                    instruction: "用 EXPLAIN QUERY PLAN 分析按城市查询客户的执行计划。观察有无索引的区别。".into(),
                    hint: "EXPLAIN QUERY PLAN SELECT * FROM customers WHERE city = '北京'".into(),
                    expected_sql: "EXPLAIN QUERY PLAN SELECT * FROM customers WHERE city = '北京'".into(),
                    validation: ValidationType::RowCount,
                },
                Exercise {
                    id: 2,
                    title: "为外键列建索引".into(),
                    instruction: "为 `orders.customer_id` 创建索引。这个列在 JOIN 时频繁使用。".into(),
                    hint: "CREATE INDEX IF NOT EXISTS idx_orders_cid ON orders(customer_id)".into(),
                    expected_sql: "CREATE INDEX IF NOT EXISTS idx_orders_cid ON orders(customer_id)".into(),
                    validation: ValidationType::RowCount,
                },
                Exercise {
                    id: 3,
                    title: "找到最高效的查询方式".into(),
                    instruction: "查询状态为'completed'的订单，尝试在创建索引前后用 EXPLAIN 对比。".into(),
                    hint: "EXPLAIN QUERY PLAN SELECT * FROM orders WHERE status = 'completed'".into(),
                    expected_sql: "EXPLAIN QUERY PLAN SELECT * FROM orders WHERE status = 'completed'".into(),
                    validation: ValidationType::RowCount,
                },
            ],
        },

        // ==================== 第9课 ====================
        Lesson {
            id: 9,
            title: "Schema 演进：零停机变更策略".into(),
            concept: "Schema 演进".into(),
            content: r##"## 核心原则：Expand-Contract

**永远不要做破坏性变更。** 先扩展（add），迁移数据，再收缩（remove）。

### 示例：重命名列 `price` → `unit_price`

```sql
-- 阶段1：Expand — 添加新列（在线，不锁表）
ALTER TABLE products ADD COLUMN unit_price REAL;

-- 阶段2：迁移 — 双写过渡期
-- 应用代码同时写旧列和新列
INSERT INTO products (name, price, unit_price) VALUES (?, ?, ?);
UPDATE products SET price = ?, unit_price = ?;

-- 阶段3：回填历史数据
UPDATE products SET unit_price = price WHERE unit_price IS NULL;

-- 阶段4：应用代码切换为只读新列（部署新版本）
-- 验证无误后：

-- 阶段5：Contract — 删除旧列（大部分 SQL 数据库不支持直接删列）
-- SQLite: 需要重建表
CREATE TABLE products_new (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    unit_price REAL NOT NULL,
    -- ... 其他列
);
INSERT INTO products_new SELECT id, name, unit_price, ... FROM products;
DROP TABLE products;
ALTER TABLE products_new RENAME TO products;
```

## 安全的 Schema 变更清单

| 操作 | 安全性 | 说明 |
|------|--------|------|
| 加新列 (nullable) | ✅ 安全 | 不影响现有数据 |
| 加新表 | ✅ 安全 | |
| 加索引 | ⚠️ 注意 | 大表上会锁住一会儿，用 `CONCURRENTLY`（PG） |
| 删列 | ❌ 危险 | 需要 expand-contract |
| 改列类型 | ❌ 危险 | 同上，需新增列 + 迁移 |
| 加 NOT NULL 约束 | ⚠️ 小心 | 新列加默认值，旧数据先填好 |
| 加外键 | ⚠️ 小心 | 先清洗数据，确保所有值有效 |

## 功能开关（Feature Flags）配合迁移

```rust
async fn get_product_price(repo: &dyn ProductRepo, id: i64) -> f64 {
    if feature_enabled("use_unit_price") {
        repo.get_unit_price(id).await  // 读新列
    } else {
        repo.get_price(id).await       // 读旧列
    }
}
```

## 版本化迁移检查

启动时检查迁移版本，不匹配则拒绝启动：

```rust
async fn validate_schema_version(pool: &Pool, expected: i32) -> Result<()> {
    let version: (i32,) = sqlx::query_as(
        "SELECT MAX(version) FROM _sqlx_migrations"
    ).fetch_one(pool).await?;

    if version.0 != expected {
        anyhow::bail!(
            "schema version mismatch: db has {}, app expects {}",
            version.0, expected
        );
    }
    Ok(())
}
```
"##.into(),
            exercises: vec![
                Exercise {
                    id: 1,
                    title: "添加新列（模拟 expand 阶段）".into(),
                    instruction: "为 `products` 表添加一个 `discount` 列（REAL，默认 0.0）。体会添加空列的零影响。".into(),
                    hint: "ALTER TABLE products ADD COLUMN discount REAL DEFAULT 0.0".into(),
                    expected_sql: "ALTER TABLE products ADD COLUMN discount REAL DEFAULT 0.0".into(),
                    validation: ValidationType::RowCount,
                },
                Exercise {
                    id: 2,
                    title: "回填数据（模拟迁移阶段）".into(),
                    instruction: "给前5个商品设置不同的折扣值（模拟业务逻辑更新）。验证数据更新成功。".into(),
                    hint: "UPDATE products SET discount = ... WHERE ...".into(),
                    expected_sql: "SELECT id, name, discount FROM products ORDER BY id LIMIT 5".into(),
                    validation: ValidationType::RowCount,
                },
                Exercise {
                    id: 3,
                    title: "数据一致性校验".into(),
                    instruction: "查询打折后价格（price * (1 - discount)），确认 discount=0 的商品价格不变。".into(),
                    hint: "SELECT name, price, discount, ROUND(price * (1 - discount), 2) as final_price FROM products".into(),
                    expected_sql: "SELECT name, price, discount, ROUND(price * (1 - discount), 2) as final_price FROM products ORDER BY id".into(),
                    validation: ValidationType::Contains,
                },
            ],
        },

        // ==================== 第10课 ====================
        Lesson {
            id: 10,
            title: "监控与运维：数据库可观测性".into(),
            concept: "监控运维".into(),
            content: r##"## 关键指标

### 应用层指标
```rust
use std::sync::atomic::{AtomicU64, Ordering};

static QUERY_COUNT: AtomicU64 = AtomicU64::new(0);
static ERROR_COUNT: AtomicU64 = AtomicU64::new(0);

async fn instrumented_query(pool: &Pool, sql: &str) -> Result<Vec<Row>> {
    QUERY_COUNT.fetch_add(1, Ordering::Relaxed);
    let start = Instant::now();
    let result = sqlx::query(sql).fetch_all(pool).await;
    let elapsed = start.elapsed().as_millis();

    // 记录耗时分布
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
async fn collect_pool_metrics(pool: &Pool) {
    let size = pool.size();
    let idle = pool.num_idle();
    let active = size - idle;
    tracing::info!(
        pool_size = size,
        pool_idle = idle,
        pool_active = active,
    );
    // 如果你的监控系统支持，发送到 Prometheus/Datadog
}
```

## 健康检查端点

```rust
// GET /health
async fn health_check(State(pool): State<Arc<Pool>>) -> Json<Value> {
    let db_ok = sqlx::query("SELECT 1").execute(&*pool).await.is_ok();

    Json(json!({
        "status": if db_ok { "healthy" } else { "unhealthy" },
        "database": if db_ok { "connected" } else { "disconnected" },
        "pool": {
            "size": pool.size(),
            "idle": pool.num_idle(),
        }
    }))
}
```

## 备份策略

### SQLite 备份
```bash
# 在线备份（.backup 命令在连接中执行，不阻塞读写）
sqlite3 app.db ".backup 'backup_$(date +%Y%m%d_%H%M%S).db'"
```

```rust
// 从 Rust 代码触发备份
use sqlx::SqliteConnection;

async fn backup_db(pool: &Pool, backup_path: &str) -> Result<()> {
    let mut src = pool.acquire().await?;
    let mut dst = SqliteConnection::connect(
        &format!("sqlite:{}", backup_path)
    ).await?;

    // 使用 SQLite backup API
    sqlx::query("VACUUM INTO ?")
        .bind(backup_path)
        .execute(&*pool)
        .await?;
    Ok(())
}
```

## 告警规则

| 条件 | 告警级别 | 动作 |
|------|----------|------|
| 连接池 idle=0 持续 5 分钟 | Warning | 考虑增加 max_connections |
| acquire_timeout 次数 > 0 | Critical | 连接池耗尽，立即扩容 |
| P95 查询耗时 > 500ms | Warning | 分析慢查询日志 |
| 连续 3 次健康检查失败 | Critical | 自动重启或切备库 |

> 本项目的 `/api/stats` 返回连接池状态，`/api/health` 检查连通性。
> 可配合 Prometheus + Grafana 采集这些端点实现可视化监控。
"##.into(),
            exercises: vec![
                Exercise {
                    id: 1,
                    title: "查询连接池状态".into(),
                    instruction: "对 SQLite 执行 `PRAGMA database_list`，查看当前连接的数据库文件信息。这是最基础的运维查询。".into(),
                    hint: "PRAGMA database_list".into(),
                    expected_sql: "PRAGMA database_list".into(),
                    validation: ValidationType::RowCount,
                },
                Exercise {
                    id: 2,
                    title: "检查数据库文件大小".into(),
                    instruction: "使用 `PRAGMA page_count` 和 `PRAGMA page_size` 计算数据库文件占用空间。page_count × page_size = 文件大小。".into(),
                    hint: "执行两个 PRAGMA：page_count 和 page_size".into(),
                    expected_sql: "SELECT 'page_count' as metric, page_count as value FROM pragma_page_count UNION ALL SELECT 'page_size', page_size FROM pragma_page_size".into(),
                    validation: ValidationType::RowCount,
                },
                Exercise {
                    id: 3,
                    title: "慢查询模拟与耗时统计".into(),
                    instruction: "写一个跨3表的聚合查询（customers + orders + order_items），按月份汇总销售额。观察返回的 `execution_time_ms`。".into(),
                    hint: "strftime('%Y-%m', order_date) + JOIN 三表 + GROUP BY".into(),
                    expected_sql: "SELECT strftime('%Y-%m', o.order_date) as month, SUM(oi.quantity * oi.unit_price) as revenue FROM orders o JOIN order_items oi ON o.id = oi.order_id GROUP BY month ORDER BY month".into(),
                    validation: ValidationType::Contains,
                },
            ],
        },
    ]
}

pub fn lesson_summaries() -> Vec<LessonSummary> {
    all_lessons()
        .iter()
        .map(|l| LessonSummary {
            id: l.id,
            title: l.title.clone(),
            concept: l.concept.clone(),
            exercise_count: l.exercises.len(),
        })
        .collect()
}

pub fn get_lesson(id: usize) -> Option<Lesson> {
    all_lessons().into_iter().find(|l| l.id == id)
}

pub fn get_exercise(lesson_id: usize, exercise_id: usize) -> Option<Exercise> {
    get_lesson(lesson_id).and_then(|l| l.exercises.into_iter().find(|e| e.id == exercise_id))
}
