# 类型安全：sqlx 编译期校验与 FromRow

> **概念**：类型安全

## 三种查询方式对比

```rust
// ❌ 方式1：完全动态（无编译期检查）
let row: Option<sqlx::sqlite::SqliteRow> =
    sqlx::query("SELECT name, price FROM products WHERE id = ?")
        .bind(id).fetch_optional(&pool).await?;
let name: String = row.unwrap().get(0);  // 列序号或类型写错，运行时才报错

// ✅ 方式2：query_as + FromRow（运行时类型映射）
#[derive(sqlx::FromRow)]
struct Product { id: i64, name: String, price: f64 }

let product = sqlx::query_as::<_, Product>(
    "SELECT id, name, price FROM products WHERE id = ?"
).bind(id).fetch_optional(&pool).await?;

// ✅✅ 方式3：query_as! 宏（编译期验证 SQL 语法 + 列名与类型匹配）
let product = sqlx::query_as!(Product,
    "SELECT id, name, price FROM products WHERE id = ?",
    id
).fetch_optional(&pool).await?;
// 列名写错、类型不匹配，cargo build 直接报错！
```

方式 3 不要求 `Product` 实现 `FromRow`——宏在编译期按查询结果的列生成字段赋值代码。

## query_as! 的原理与代价

`query_as!` 在编译时需要连接一个**真实的数据库**（读取 `DATABASE_URL` 环境变量）来校验 SQL 并推断每列的 Rust 类型。这意味着：

- 开发机上要有可用的数据库（或者与本课程一样用 SQLite 文件，零配置）
- CI 环境中要么启动一个临时数据库，要么使用 **offline 模式**（预先把校验结果导出到 `.sqlx/` 目录）

```bash
# 准备离线数据（需要 sqlx-cli）
cargo sqlx prepare --database-url sqlite:app.db

# 产生 .sqlx/query-{hash}.json 文件，提交到 Git
# 之后 CI 无需数据库即可编译
SQLX_OFFLINE=true cargo build
```

代价是每次改 SQL 都要重新 `prepare`，所以很多团队只在核心查询上使用 `query_as!`，其余用 `query_as::<_, T>`。

## NULL 处理

数据库里的 `NULL` 在 Rust 中必须映射成 `Option<T>`，否则 `FromRow` / `query_as!` 会在解码时报错：

```rust
#[derive(sqlx::FromRow)]
struct Order {
    id: i64,
    customer_id: Option<i64>,     // 外键允许 NULL => Option
    status: String,               // NOT NULL 列可用非 Option
    completed_at: Option<String>, // NULL => None
}
```

本项目 `repo.rs` 里的 `Product.created_at: Option<String>` 就是因为建表语句中该列只有 `DEFAULT`，没有 `NOT NULL`。

## SQLite 的类型亲和性

SQLite 是动态类型系统，列类型只是"亲和性"（type affinity）。声明为 `TEXT` 的列一样可以存整数，`price REAL` 也可能存进一段文本。sqlx 在解码时会做严格检查并报 `ColumnDecode` 错误，这正是方式 2 / 3 比裸 `query` 安全的地方。想从源头收紧约束，可以在建表时使用 `STRICT` 表（SQLite 3.37+）：

```sql
CREATE TABLE products (
    id INTEGER PRIMARY KEY,
    price REAL NOT NULL
) STRICT;  -- 类型不匹配直接报错，而不是静默转换
```

## 项目规范

- `FromRow` 模型与 Repository 放在一起（本项目是 `src/repo.rs`），API 的 DTO 放在 `src/models.rs`
- 用 `query_as::<_, T>` 而非裸 `query`，至少有运行时类型保护
- 核心查询优先用 `query_as!`，其余查询逐步迁移
- Repo 层返回 Model，Handler 层转为 DTO（避免暴露数据库细节，比如不在 API 里透出 `created_at` 的原始格式）

## 📝 本课练习

### 练习 1：指定列查询（模拟 FromRow 行为）

只查询商品的 `id`、`name`、`price` 三列（不要用 `SELECT *`），按 id 排序取前 5 条。`query_as!` 生成的代码正是按这个列清单逐列解码的——多余的列会被忽略，缺少的列会编译失败。

> 💡 **提示**：SELECT id, name, price FROM products ORDER BY id LIMIT 5

<!--
validation: Contains
expected_sql: SELECT id, name, price FROM products ORDER BY id LIMIT 5
-->

### 练习 2：NULL 值处理

查询所有客户及其**已发货（shipped）**订单的 ID：`LEFT JOIN`，状态条件写在 `ON` 里，按客户 id 排序。只有 2 个客户有已发货订单，其余 6 行的 `order_id` 会是 `NULL`——在 Rust 侧这一列必须声明为 `Option<i64>`。再试试把条件挪到 `WHERE`，对比少了 6 行：`WHERE` 过滤的是连接之后的结果，`NULL` 行会被整个过滤掉。

> 💡 **提示**：LEFT JOIN orders o ON c.id = o.customer_id AND o.status = 'shipped'

<!--
validation: Contains
expected_sql: SELECT c.name, o.id FROM customers c LEFT JOIN orders o ON c.id = o.customer_id AND o.status = 'shipped' ORDER BY c.id
-->

### 练习 3：类型边界测试

查询价格最高的 3 个商品，显示名称和价格。验证 `REAL` 列的排序是按数值而不是按字符串进行的（如果是字符串排序，`'899.0'` 会排在 `'14999.0'` 前面，前 3 名就错了）。

> 💡 **提示**：ORDER BY price DESC LIMIT 3

<!--
validation: Contains
expected_sql: SELECT name, price FROM products ORDER BY price DESC LIMIT 3
-->
