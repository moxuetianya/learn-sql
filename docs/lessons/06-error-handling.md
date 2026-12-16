# 错误处理：从 sqlx::Error 到 HTTP 响应

> **概念**：错误处理

## 错误分层

```
sqlx::Error  →  RepoError  →  AppError  →  HTTP Response
  (数据库)      (数据层)       (业务层)      (API 层)
```

每一层只关心自己能处理的事：Repo 把"没查到"和"数据库挂了"区分开，业务层把"没查到"翻译成"资源不存在"，API 层再翻译成 404。底层的 `sqlx::Error` 不应该原样透给用户——它可能包含表名、列名甚至 SQL 片段。

## 定义应用错误类型

下面用 `thiserror` 派生 `Display`（本项目没有引入这个依赖，手写 `impl Display` 也完全可以）：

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
                tracing::error!(error = %e, "database error");
                (StatusCode::INTERNAL_SERVER_ERROR, "internal error".into())
            }
            AppError::Duplicate(_) => (StatusCode::CONFLICT, self.to_string()),
            AppError::Validation(_) => (StatusCode::BAD_REQUEST, self.to_string()),
        };
        (status, Json(json!({ "error": message }))).into_response()
    }
}
```

关键在于 `Database` 分支：**错误细节只进日志，不进响应**。

## Repo 层的错误处理

```rust
impl ProductRepoImpl {
    async fn find_by_id(&self, id: i64) -> Result<Product, AppError> {
        sqlx::query_as::<_, Product>("SELECT * FROM products WHERE id = ?")
            .bind(id)
            .fetch_optional(&*self.pool)  // 不存在的行返回 None，而不是 Err
            .await?                        // sqlx::Error 通过 #[from] 自动转换
            .ok_or(AppError::NotFound(format!("product {id}")))
    }
}
```

区分两种"没结果"：`fetch_one` 查不到会返回 `Err(RowNotFound)`，`fetch_optional` 则返回 `Ok(None)`。需要表达"不存在"时优先用后者，语义更清楚。

## 本项目的做法

`src/routes.rs` 目前直接把 `(StatusCode, Json<ApiError>)` 元组作为 handler 的错误类型，`?` 配合 `map_err` 把 `sqlx::Error` 转成 500。这对只有几个端点的小项目足够直白；当 handler 增多、重复的 `map_err` 开始蔓延时，再引入上面的 `AppError` 并给 handler 统一返回 `Result<Json<T>, AppError>`。

## 重试策略（针对瞬时故障）

只有**幂等**且**可能瞬时失败**的操作才值得重试，例如 SQLite 的 `database is locked`。指数退避是最常见的做法：

```rust
use std::fmt::Display;
use std::time::Duration;

async fn with_retry<T, E, Fut, F>(mut f: F, max: u32) -> Result<T, E>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<T, E>>,
    E: Display,
{
    for attempt in 1..=max {
        match f().await {
            Ok(v) => return Ok(v),
            Err(e) if attempt < max => {
                tracing::warn!(error = %e, attempt, "transient error, retrying");
                tokio::time::sleep(Duration::from_millis(2u64.pow(attempt) * 100)).await;
            }
            Err(e) => return Err(e),
        }
    }
    unreachable!("max >= 1 guarantees at least one attempt")
}

// 用法：with_retry(|| repo.find_by_id(id), 3).await
```

## 常见 sqlx::Error 变体

| 错误 | 含义 | 处理 |
|------|------|------|
| `RowNotFound` | `fetch_one` 无匹配 | 改用 `fetch_optional`，或映射为 NotFound |
| `ColumnNotFound` | 列名不存在 | 改用 `query_as!` 让它在编译期暴露 |
| `ColumnDecode` | 列类型与 Rust 类型不匹配 | 检查 `Option`、`REAL`/`INTEGER` 映射 |
| `Database(e)` | 数据库返回错误 | 按 `e.code()` / `e.message()` 细分：约束冲突 → 409 |
| `PoolTimedOut` | 获取连接超时 | 增加 `max_connections` 或缩短事务 |
| `Io` | 磁盘/文件错误 | 重试或告警 |

## 📝 本课练习

### 练习 1：模拟 RowNotFound

查询 id=99999 的商品（不存在），观察返回了 **0 行**——在 Rust 侧，`fetch_optional` 会给出 `None`，`fetch_one` 则给出 `Err(RowNotFound)`。生产代码中这应映射为 HTTP 404。

> 💡 **提示**：SELECT * FROM products WHERE id = 99999

<!--
validation: RowCount
expected_sql: SELECT * FROM products WHERE id = 99999
-->

### 练习 2：唯一约束冲突

`customers.email` 有 `UNIQUE` 约束。先在「自由探索」中执行一条插入已存在邮箱（`zhangsan@example.com`）的 INSERT，观察 `UNIQUE constraint failed` 错误——这就是 `sqlx::Error::Database` 中应当映射为 409 Conflict 的情况。然后在这里提交一条查询，确认该邮箱仍然只有 1 条记录（1 行）。

> 💡 **提示**：INSERT INTO customers (name, email, city) VALUES ('test', 'zhangsan@example.com', 'test')
> 本题提交：SELECT COUNT(*) as c FROM customers WHERE email = 'zhangsan@example.com'

<!--
validation: RowCount
expected_sql: SELECT COUNT(*) as c FROM customers WHERE email = 'zhangsan@example.com'
-->

### 练习 3：外键约束检查

同样在「自由探索」中尝试插入一条引用不存在 `order_id`（999）的 `order_items`，确认 `FOREIGN KEY constraint failed`——前提是连接开启了 `foreign_keys`（见第 1 课）。然后在这里提交查询，确认没有 order_id=999 的脏数据（0 行）。

> 💡 **提示**：INSERT INTO order_items (order_id, product_id, quantity, unit_price) VALUES (999, 1, 1, 10)
> 本题提交：SELECT COUNT(*) as c FROM order_items WHERE order_id = 999

<!--
validation: RowCount
expected_sql: SELECT COUNT(*) as c FROM order_items WHERE order_id = 999
-->
