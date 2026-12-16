# Repository 模式：隔离数据访问逻辑

> **概念**：Repository

## 为什么需要 Repository 层？

直接在 handler 里写 SQL 会导致：

- 业务逻辑和 SQL 耦合，测试困难
- 相同查询散落各处，难以统一修改
- 无法做单元测试（必须连真实数据库）

Repository 模式的核心是：**用一个 trait 描述"数据访问能做什么"，用结构体封装"具体怎么做"**。Handler 只依赖 trait，不知道 SQL 的存在。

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

// 3. Handler 中使用（错误处理见第 6 课）
async fn list_products(
    State(repo): State<Arc<dyn ProductRepo>>,
    Query(params): Query<PaginationParams>,
) -> Json<PaginatedResponse<Product>> {
    let (items, total) = repo.list_paginated(params.page, params.per_page).await?;
    Json(PaginatedResponse { items, total, page: params.page })
}
```

几个设计要点：

- **`Option` 表达"可能不存在"**：`find_by_id` 返回 `Option<Product>`，由 handler 决定如何映射成 404，Repo 不替业务层做决定。
- **参数化而不是拼 SQL**：`search` 把 `keyword`、`min`、`max` 作为参数传入，内部用 `?` 绑定，天然避免注入。
- **返回 Model 而不是 `Row`**：Repo 对外只暴露强类型结构体，`sqlx::Row` 不越过 Repo 边界。

## 目录结构约定

随着项目变大，推荐按层拆分目录：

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

> 本项目为了便于阅读采用了扁平布局：`src/repo.rs` 中有完整的 `ProductRepo` / `CustomerRepo` 接口与实现（`FromRow` 模型也在同一文件），`src/routes.rs` 是 handler 层，`src/models.rs` 则是 API 的请求/响应 DTO。Repository 模式要求 **Model（数据库形状）与 DTO（API 形状）分开**，这两组文件正好对应。

## 📝 本课练习

### 练习 1：分页查询实现

写一条 SQL，查询 `products` 表的第 2 页数据（每页 5 条），按 ID 升序。这就是 Repository 中 `list_paginated` 的核心 SQL。

> 💡 **提示**：LIMIT 5 OFFSET 5

<!--
validation: Contains
expected_sql: SELECT * FROM products ORDER BY id LIMIT 5 OFFSET 5
-->

### 练习 2：参数化搜索

查询名称中包含 `o` 且价格在 100 到 5000 之间的商品。对应 Repository 的 `search` 方法（三个 `?` 绑定分别是 `%o%`、100、5000）。

> 💡 **提示**：WHERE name LIKE '%o%' AND price BETWEEN 100 AND 5000

<!--
validation: Contains
expected_sql: SELECT * FROM products WHERE name LIKE '%o%' AND price BETWEEN 100 AND 5000 ORDER BY price
-->

### 练习 3：聚合统计查询

按类别统计：显示类别名、商品数量、平均价格（保留两位小数）、总库存。对应 `stats_by_category` 方法——注意要用 `LEFT JOIN` 保留没有商品的类别，用 `COUNT(p.id)` 而不是 `COUNT(*)` 才能让空类别计为 0。

> 💡 **提示**：LEFT JOIN categories + GROUP BY + AVG/SUM/COUNT

<!--
validation: Contains
expected_sql: SELECT c.name, COUNT(p.id), ROUND(AVG(p.price),2), SUM(p.stock) FROM categories c LEFT JOIN products p ON c.id = p.category_id GROUP BY c.id ORDER BY c.id
-->
