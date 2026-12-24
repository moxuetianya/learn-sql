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

sqlx 会在**目标数据库内部**（SQLite 即 `demo.db` 文件里、PG 即 `public._sqlx_migrations`）创建 `_sqlx_migrations` 表，记录已应用的迁移（不在代码仓库里，备份/拷贝数据库会一起带走）：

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

sqlx 支持成对的可逆迁移。`sqlx migrate add -r <name>` 会生成两个成对文件：

```
migrations/
├── 20240201000000_add_deleted_at.up.sql     -- ALTER TABLE users ADD COLUMN deleted_at TEXT;
└── 20240201000000_add_deleted_at.down.sql   -- ALTER TABLE users DROP COLUMN deleted_at;
```

```bash
sqlx migrate run    -- 依次执行所有 up.sql
sqlx migrate revert -- 回滚最近一次迁移，执行对应的 down.sql 并删除该版本记录
```

这是 **0.7 及以上版本** 的能力（依赖 `.up.sql` / `.down.sql` 后缀）。网上有些资料说"在同一文件里用 `-- migrate:down` 注释写回滚 SQL"，那是 goose、Flyway 等工具的约定，**sqlx 并不支持**。单向 `.sql` 迁移不可 revert；生产回滚优先"向后兼容的旧代码 + 前向修复迁移"。

### 迁移的执行细节

1. 拿迁移锁（PG advisory lock / MySQL `GET_LOCK`；SQLite 无独立锁，靠单写者 + 事务，并发注意 `busy_timeout`）；
2. 已应用版本跳过；内容与 checksum 不符直接报错；DB 有而迁移集合缺失（二进制比库旧）报 missing migration；
3. 每条迁移默认与 `_sqlx_migrations` 记账写入在**同一事务**提交，避免执行成功却没记账导致重复执行；
4. 失败留下 `success = false`（dirty），下次报错需人工确认库状态；
5. 文件最开头写 `-- no-transaction` 可脱离事务（PG 的 `CREATE INDEX CONCURRENTLY` 等必须如此）。

### 开发时调试迁移

本地未合并前迁移是草稿，可随意改删重置；已合并/已应用到共享环境后冻结，只增不改。

```bash
rm -f demo.db*                  # ① 删开发库从零重放（验证迁移链可重放）
sqlx database reset -y          # ② 重置数据库并重跑迁移（仅开发库）
sqlx migrate revert && sqlx migrate run   # ③ 可逆迁移反复改
sqlx migrate run --database-url "sqlite:///tmp/mig-test.db?mode=rwc"  # ④ 临时库验证
```

- 改了已应用文件报 checksum mismatch：本地删库重跑或 revert；共享/生产写新迁移修正；
- `migrate!()` 是编译期宏，改完迁移文件必须重新编译；
- 除空库重放外，再拿一份接近线上的旧库验证升级路径；CI 里空库跑全链。

### 从旧系统导入数据

schema 迁移负责建表，**大规模数据导入用独立 ETL 脚本/Job**，不要塞进日常迁移链（写死路径、内嵌二进制失效、长事务占迁移锁）。流程：跑迁移建好表（可加 `staging_*`）→ 导入原始数据（SQLite `ATTACH` + `INSERT SELECT`；PG `\copy`；MySQL `LOAD DATA`）→ 转换（字段映射、枚举归一、时区、单位如元→分、旧 ID 映射、按外键顺序）→ 分批 + 幂等（`ON CONFLICT`）→ 校验行数/金额汇总/约束 → 切流量。小规模一次性数据可直接写迁移（`INSERT ... SELECT` + `ON CONFLICT DO NOTHING`）。dump 里的个人信息不要提交 git。

**防止导入出错**：备份必须做但不够（SQLite `.backup` / PG `pg_dump -Fc` 或快照，且要验证可恢复并记录基线）。真正防错靠：先 profiling 源数据并明确字段映射 → 原样进 `staging_*` 表、用 `id_map` 保留旧 ID 映射 → 在副本上全流程演练（字段抽样 + 行数/金额对账 + 跑两遍验幂等）→ 分批事务 + 唯一键幂等 upsert/`import_run_id` + 批状态表断点续跑 + 启动断言目标环境 → 导入后自动对账（行数/汇总/孤儿/约束，PG `ANALYZE`）→ 失败优先只清本次导入目标表，最坏才停写恢复备份。目标表是全新表最安全；就地向生产已有表灌数据必须先 expand。详见 `lessons/17-Rust-sqlx进阶.md` §5.7。

### 部署与版本对齐

迁移脚本是发布制品的一部分：`migrate!()` 内嵌进二进制启动执行；生产更常见的是流水线显式执行 `sqlx migrate run`（独立 DDL 账号/Job），应用启动只校验版本。推荐顺序：构建 → 测试（空库跑迁移）→ 备份 → 迁移 → 滚动部署应用 → 冒烟。滚动发布要求迁移**向后兼容**（先加列、不立刻删列/加严格约束，expand-contract）；代码版本与数据库版本必须对齐。详细展开见 `lessons/17-Rust-sqlx进阶.md` §5。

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
