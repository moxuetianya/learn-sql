# 迁移管理：让 Schema 可追溯、可回滚

> **概念**：Migrations

## 迁移是什么？

迁移是一系列 SQL 变更脚本，按顺序应用到数据库。类似 Git 对代码做版本管理，迁移对数据库 Schema 做版本管理：每次结构变更都对应一个带版本号的文件，任何人都能从空库一路跑到最新结构。

## 迁移文件命名规范

```
migrations/
├── 20240101000000_create_users.sql       # 创建用户表
├── 20240101000001_create_products.sql    # 创建商品表
├── 20240115000000_add_email_index.sql    # 添加邮箱索引
└── 20240201000000_add_deleted_at.sql     # 软删除字段
```

**命名规则：** `{VERSION}_{description}.sql`，`VERSION` 必须是数字，推荐用时间戳 `YYYYMMDDHHmmss` 保证顺序。本项目的 `001_init.sql` 用的是简单的递增序号，同样合法。

## sqlx migrate 工作流

```bash
# 安装 CLI（只装 SQLite 支持，避免拉起 PostgreSQL/MySQL 客户端库）
cargo install sqlx-cli --no-default-features --features sqlite

# 创建迁移文件（生成 migrations/<时间戳>_create_users.sql）
sqlx migrate add create_users

# 运行迁移（正向）
sqlx migrate run --database-url sqlite:app.db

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

`checksum` 是 SQL 内容的 SHA-384。如果某个已应用的迁移文件事后被改动，`migrate run` 会因校验和不一致而拒绝执行——这是刻意的保护：**已应用的迁移文件是不可变的历史，要改结构就新增一个迁移**。

## 可逆迁移（up / down）

sqlx 支持成对的可逆迁移。`sqlx migrate add -r <name>` 会生成一个目录，内含两个文件：

```
migrations/
└── 20240201000000_add_deleted_at/
    ├── up.sql      -- ALTER TABLE users ADD COLUMN deleted_at TEXT;
    └── down.sql    -- ALTER TABLE users DROP COLUMN deleted_at;
```

```bash
sqlx migrate run    -- 依次执行所有 up.sql
sqlx migrate revert -- 回滚最近一次迁移，执行对应的 down.sql
```

这是 **0.7 及以上版本** 的能力（依赖 `.up.sql` / `.down.sql` 后缀）。网上有些资料说"在同一文件里用 `-- migrate:down` 注释写回滚 SQL"，那是 goose、Flyway 等工具的约定，**sqlx 并不支持**。

## 本项目的做法：手写极简迁移器

本项目没有使用 sqlx 自带的迁移器，而是在 `src/db.rs` 里用 `include_str!` 嵌入 `migrations/001_init.sql`，启动时去掉注释行、按 `;` 切分逐条执行；若 `products` 表已有数据就整体跳过。这足以支撑一个学习项目，但缺少版本记录、校验和与回滚能力——把它改造成真正的 `sqlx::migrate!()` 是一个很好的练习。注意 sqlx 0.8 的默认 feature 里已经包含了 `migrate`（本项目没有关闭默认 feature），所以这一步不需要改 `Cargo.toml`。

> `/api/migrations` 返回的是 `sqlite_master` 中所有对象的建表 SQL（即数据库**现状**），并不是迁移历史。

## CI/CD 集成

```yaml
# GitHub Actions
- name: Run migrations
  run: |
    cargo install sqlx-cli --no-default-features --features sqlite
    sqlx migrate run --database-url ${{ secrets.DATABASE_URL }}
```

## 迁移编写原则

1. **每条迁移只做一件事** — 一个文件只改一个表或一个字段
2. **只前进，不改历史** — 已应用的文件永远不再修改；要撤回就新增一个反向迁移
3. **幂等性** — 用 `CREATE TABLE IF NOT EXISTS`、`CREATE INDEX IF NOT EXISTS`；注意 SQLite **不支持** `ADD COLUMN IF NOT EXISTS`（那是 PostgreSQL 的语法），需要先用 `PRAGMA table_info(tbl)` 判断列是否存在
4. **避免破坏性变更** — 先加新列，验证后再删旧列（expand-contract 模式，详见第 9 课）
5. **迁移中不写业务数据** — 迁移只改 Schema，初始数据用 seed 脚本。本项目的 `001_init.sql` 为了方便把 Schema 和示例数据放在了一起，真实项目建议拆开

## 📝 本课练习

### 练习 1：检视现有 Schema

动手迁移之前先检视现状。查询 `sqlite_master`，列出当前所有表的名称和建表语句（`sql` 列）。`/api/migrations` 端点查的也是这张表（它不区分表和索引，一并返回）。

> 💡 **提示**：SELECT name, sql FROM sqlite_master WHERE type='table' ORDER BY name

<!--
validation: RowCount
expected_sql: SELECT name, sql FROM sqlite_master WHERE type = 'table' ORDER BY name
-->

### 练习 2：添加索引的迁移

为 `orders` 表的 `status` 列创建一个索引，加速按状态查询订单。使用 `IF NOT EXISTS` 让它可以重复执行（幂等）。

> 💡 **提示**：CREATE INDEX IF NOT EXISTS idx_orders_status ON orders(status)

<!--
validation: RowCount
expected_sql: CREATE INDEX IF NOT EXISTS idx_orders_status ON orders(status)
-->

### 练习 3：存在性检查

查询 `sqlite_master` 验证上面创建的索引是否存在（应返回 1 行）。迁移脚本中常用这种检查来实现幂等。

> 💡 **提示**：WHERE type='index' AND name='idx_orders_status'

<!--
validation: RowCount
expected_sql: SELECT * FROM sqlite_master WHERE type = 'index' AND name = 'idx_orders_status'
-->
