# 测试策略：可复现的数据库测试

> **概念**：测试

## 数据库测试的挑战

- **隔离性**：测试之间不能互相影响
- **可重复性**：每次运行结果必须一致
- **速度**：测试要快才能频繁运行

SQLite 在这三点上天然占优：一个文件甚至一块内存就是一个完整数据库，不需要外部服务。

## 方案1：内存 SQLite（推荐单元测试用）

```rust
#[tokio::test]
async fn test_create_product() {
    // 每个测试独立的内存数据库，连接断开即销毁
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

注意：`sqlite::memory:` 数据库是**按连接**存在的。如果池里开了多个连接，第二个连接看到的会是另一个空库。需要多连接时用共享缓存内存库 `sqlite:file:memdb1?mode=memory&cache=shared`，或者干脆把 `max_connections(1)`。

## 方案2：真实数据库 + 事务回滚（集成测试）

```rust
#[tokio::test]
async fn test_with_real_db() {
    let pool = SqlitePool::connect("sqlite:test.db").await.unwrap();

    // 开启事务，测试结束时回滚
    let mut tx = pool.begin().await.unwrap();
    seed_test_data(&mut tx).await.unwrap();

    // 运行被测逻辑（所有查询都走 tx）
    let result = some_business_logic(&mut tx).await.unwrap();
    assert!(result.is_ok());

    // 不 commit → tx drop 时自动回滚，数据库恢复原状
}
```

前提是被测代码接受 `&mut SqliteConnection` 或泛型 `Executor`，而不是写死 `&SqlitePool`。这也是 Repository 实现里把连接作为参数传入的好处。

## 方案3：sqlx::test 宏（需要 sqlx 的 `migrate` feature）

```rust
#[sqlx::test]
async fn test_users(pool: SqlitePool) {
    // sqlx 自动创建临时数据库、运行 migrations/ 下的迁移、注入 pool
    let repo = UserRepo::new(pool);
    let user = repo.create("alice", "alice@test.com").await.unwrap();
    assert_eq!(user.name, "alice");
}
```

`#[sqlx::test]` 默认会执行 `migrations/` 目录中的迁移，因此需要 sqlx 开启 `migrate` feature：sqlx 0.8 的默认 feature 里已经带了它（本项目没有关闭默认 feature），`migrations/001_init.sql` 的命名也符合 `<版本>_<描述>.sql` 的要求，所以不必为此改 `Cargo.toml`。本项目手写迁移器只是为了演示原理（见第 3 课），现有测试也没有用到 `#[sqlx::test]`。

## Mock Repo 用于 Handler 测试

有了 Repository trait，就可以在不碰数据库的情况下测试 handler。下面的写法依赖 `mockall`（本项目未引入）：

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use axum::{body::Body, http::{Request, StatusCode}};
    use mockall::predicate::*;
    use mockall::*;
    use tower::ServiceExt; // 提供 oneshot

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

        let app = create_router(Arc::new(mock)); // 要求 router 接受 Arc<dyn ProductRepo>
        let resp = app
            .oneshot(Request::get("/products/999").body(Body::empty()).unwrap())
            .await.unwrap();
        assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    }
}
```

要让这段代码成立，`create_router` 的状态需要从具体的 `SqlitePool` 改为 `Arc<dyn ProductRepo>`——这正是第 2 课强调"handler 依赖 trait 而非实现"的原因。

## 本项目的测试

运行 `cargo test` 会执行两组单元测试：`src/lessons.rs` 中的课程文档解析测试（检查 `docs/lessons/*.md` 全部能正确解析、每课恰好有 3 道题、答案没有泄漏到正文中），以及 `src/eval.rs` 中的结果解码测试（检查 INTEGER / REAL / TEXT / NULL / BLOB 都能正确转成 JSON）。这属于"文档即数据"的测试——课程文档格式一旦写错，测试会在 CI 阶段就拦住。

## 📝 本课练习

### 练习 1：创建测试数据

在「自由探索」中 `INSERT` 一条新客户（email=`test@test.com`），然后在这里提交查询验证它存在（1 行）。这是测试中最常见的 setup-verify 模式。若提示 `UNIQUE constraint failed`，说明之前做过本题，直接提交验证查询即可。

> 💡 **提示**：INSERT INTO customers (name, email, city) VALUES ('test', 'test@test.com', 'test')
> 本题提交：SELECT name, email FROM customers WHERE email = 'test@test.com'

<!--
validation: RowCount
expected_sql: SELECT name, email FROM customers WHERE email = 'test@test.com'
-->

### 练习 2：测试数据清理

在「自由探索」中删除刚才插入的测试客户（email='test@test.com'），然后在这里提交查询确认已被删除（0 行）。setup 与 teardown 成对出现，测试才能重复运行。

> 💡 **提示**：DELETE FROM customers WHERE email = 'test@test.com'
> 本题提交：SELECT COUNT(*) as c FROM customers WHERE email = 'test@test.com'

<!--
validation: RowCount
expected_sql: SELECT COUNT(*) as c FROM customers WHERE email = 'test@test.com'
-->

### 练习 3：数据完整性验证

验证 `order_items` 中的每条记录都引用了有效的 `orders` 和 `products`（0 行孤儿记录）。这相当于集成测试中的 referential integrity check——用 `LEFT JOIN` 找出 JOIN 不上的行。

> 💡 **提示**：LEFT JOIN 查找孤儿记录：WHERE o.id IS NULL OR p.id IS NULL

<!--
validation: RowCount
expected_sql: SELECT oi.id FROM order_items oi LEFT JOIN orders o ON oi.order_id = o.id LEFT JOIN products p ON oi.product_id = p.id WHERE o.id IS NULL OR p.id IS NULL
-->
