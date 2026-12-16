# Schema 演进：零停机变更策略

> **概念**：Schema 演进

## 核心原则：Expand-Contract

**永远不要做破坏性变更。** 先扩展（add），迁移数据，再收缩（remove）。原因是线上通常有多个应用实例在滚动发布，新旧代码会同时访问数据库，Schema 必须对两代代码都兼容。

### 示例：重命名列 `price` → `unit_price`

```sql
-- 阶段1：Expand — 添加新列（SQLite 的 ADD COLUMN 是 O(1) 元数据操作，不重写表）
ALTER TABLE products ADD COLUMN unit_price REAL;

-- 阶段2：迁移 — 双写过渡期
-- 应用代码同时写旧列和新列
INSERT INTO products (name, price, unit_price) VALUES (?, ?, ?);
UPDATE products SET price = ?, unit_price = ?;

-- 阶段3：回填历史数据
UPDATE products SET unit_price = price WHERE unit_price IS NULL;

-- 阶段4：应用代码切换为只读新列（部署新版本）

-- 阶段5：Contract — 删除旧列
ALTER TABLE products DROP COLUMN price;   -- SQLite 3.35.0+ 支持，有条件限制（见下）
```

## SQLite 对 ALTER TABLE 的支持范围

SQLite 的 `ALTER TABLE` 长期只有 `RENAME` 和 `ADD COLUMN`，后来逐步补齐：

| 操作 | 最低版本 | 说明 |
|------|----------|------|
| `ADD COLUMN` | 一直支持 | 不能带 `NOT NULL`（除非有常量默认值）、不能是 `PRIMARY KEY`/`UNIQUE`；默认值不能是 `CURRENT_TIMESTAMP` 等表达式 |
| `RENAME COLUMN` | 3.25.0 | 自动更新引用该列的索引、触发器和视图 |
| `DROP COLUMN` | 3.35.0 | 列不能被索引、约束、触发器或视图引用；不能是主键 |
| `RENAME TO` | 一直支持 | 重命名表 |
| 改列类型、加约束 | 不支持 | 需要重建表：建新表 → `INSERT INTO new SELECT ...` → `DROP` → `RENAME`，建议在事务中完成 |

本项目链接的是系统的 libsqlite3（sqlx 未开启 `bundled` feature）。上表的能力分别要求 SQLite 3.25 / 3.35 以上，近几年的发行版都满足；可以在「自由探索」里执行 `SELECT sqlite_version()` 确认。

## 安全的 Schema 变更清单

| 操作 | 安全性 | 说明 |
|------|--------|------|
| 加新列 (nullable) | ✅ 安全 | 不影响现有数据 |
| 加新表 | ✅ 安全 | |
| 加索引 | ⚠️ 注意 | 大表上会锁住一会儿；PostgreSQL 可用 `CONCURRENTLY`，SQLite 没有等价选项，尽量在低峰执行 |
| 删列 | ❌ 危险 | 需要 expand-contract，确认没有旧代码在读 |
| 改列类型 | ❌ 危险 | SQLite 不支持，需新增列 + 迁移 + 重建表 |
| 加 NOT NULL 约束 | ⚠️ 小心 | 新列加默认值，旧数据先填好 |
| 加外键 | ⚠️ 小心 | 先清洗数据，确保所有值有效；SQLite 加外键需重建表并开启 `PRAGMA foreign_keys` 检查 |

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

开关让"切读新列"成为一个可以随时回退的运行时决策，而不是一次不可逆的部署。

## 版本化迁移检查

使用 sqlx 迁移时，可以在启动时校验数据库处于期望的版本，不匹配则拒绝启动，避免"代码新、Schema 旧"的静默错误：

```rust
async fn validate_schema_version(pool: &SqlitePool, expected: i64) -> anyhow::Result<()> {
    let version: (Option<i64>,) = sqlx::query_as(
        "SELECT MAX(version) FROM _sqlx_migrations WHERE success = 1"
    ).fetch_one(pool).await?;

    if version.0 != Some(expected) {
        anyhow::bail!(
            "schema version mismatch: db has {:?}, app expects {}",
            version.0, expected
        );
    }
    Ok(())
}
```

本项目的手写迁移器只判断"表里有没有数据"，没有版本概念——这是把它换成 `sqlx::migrate!()` 的又一个理由（见第 3 课）。

## 📝 本课练习

### 练习 1：添加新列（模拟 expand 阶段）

在「自由探索」中执行 `ALTER TABLE products ADD COLUMN discount REAL DEFAULT 0.0`（若报 `duplicate column name` 说明之前已添加过，跳过即可）。然后在这里提交一条查询，查看 id=1 商品的 `name` 和新列 `discount`（1 行，discount 应为 0）。如果忘了执行 ALTER，这条查询会报 `no such column`——用查询来校验 DDL 是否生效，正是迁移脚本末尾常见的做法。

> 💡 **提示**：ALTER TABLE products ADD COLUMN discount REAL DEFAULT 0.0
> 本题提交：SELECT id, name, discount FROM products WHERE id = 1

<!--
validation: RowCount
expected_sql: SELECT id, name, discount FROM products WHERE id = 1
-->

### 练习 2：回填数据（模拟迁移阶段）

在「自由探索」中给前 5 个商品设置不同的折扣值（例如 `UPDATE products SET discount = 0.1 WHERE id = 1`），然后在这里提交查询，查看前 5 个商品的 id、name、discount（5 行）。

> 💡 **提示**：UPDATE products SET discount = ... WHERE id = ...
> 本题提交：SELECT id, name, discount FROM products ORDER BY id LIMIT 5

<!--
validation: RowCount
expected_sql: SELECT id, name, discount FROM products ORDER BY id LIMIT 5
-->

### 练习 3：数据一致性校验

查询每个商品的名称、原价、折扣和折后价（`price * (1 - discount)`，保留两位小数），按 id 排序。确认 `discount = 0` 的商品折后价等于原价——回填脚本没有误伤其他行。

> 💡 **提示**：SELECT name, price, discount, ROUND(price * (1 - discount), 2) as final_price FROM products

<!--
validation: Contains
expected_sql: SELECT name, price, discount, ROUND(price * (1 - discount), 2) as final_price FROM products ORDER BY id
-->
