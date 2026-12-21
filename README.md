# Learn SQL

一个用 **Rust + Axum + SQLite** 搭建的交互式 SQL 学习平台：左边是课程，下方是 SQL 编辑器，写完立刻执行、自动判题。课程内容以 Markdown 文档维护（`docs/lessons/`），既可以在 GitHub 上直接阅读，也可以在 Web 界面里边读边练。

仓库同时收录一套 **SQL 完整教程**（`lessons/`，00–24 共 25 篇，面向 Rust 后端：SQL 语言核心 → 事务与性能 → 数据建模 → sqlx / Diesel / SeaORM / Axum 实战 → 权限与备份恢复），以及配套的 `setup/` 示例库脚本和两个可运行项目，见文末 [SQL 完整教程](#sql-完整教程)。

[课程目录](#课程目录) · [快速开始](#快速开始) · [API 一览](#api-一览) · [开发指南](#开发指南) · [SQL 完整教程](#sql-完整教程)

## 功能特性

- **10 节课、30 道练习**：覆盖连接池、Repository 模式、迁移、类型安全、事务、错误处理、测试、查询优化、Schema 演进、监控运维——"用 Rust 写数据库应用"会遇到的全部环节。每课先讲原理，再用 SQL 练习在示例库上验证。
- **自动判题**：学生 SQL 与参考答案在同一数据库上执行并比对结果，支持 `RowCount` / `ExactMatch` / `Contains` 三种判定方式。
- **自由探索**：任意 SQL 即写即跑，查看建表语句、`EXPLAIN QUERY PLAN`、`PRAGMA` 都可以。
- **文档即课程**：课程正文与习题全部来自 `docs/lessons/*.md`，编译期嵌入二进制，运行时不依赖外部文件；`cargo test` 校验文档格式。

## 技术栈

| 组件 | 选型 | 说明 |
|------|------|------|
| 语言 | Rust（2021 edition） | 需要 1.85+ 稳定版工具链（`repo.rs` 用到了 `AsyncFnOnce`） |
| Web 框架 | Axum 0.8 | 路由 + `State` 注入连接池 |
| 数据库 | SQLite（sqlx 链接系统的 libsqlite3，未开启 `bundled` feature） | WAL 模式，单文件 `learn-sql.db` |
| SQL 工具 | sqlx 0.8 | 连接池、`query_as` + `FromRow`、事务 |
| 日志 | tracing + tracing-subscriber | 通过 `RUST_LOG` 控制级别 |
| 前端 | 原生 HTML / CSS / JS（`static/`） | 内置一个 Markdown 子集渲染器，无构建步骤 |

## 快速开始

### 环境要求

- Rust 工具链（rustup 安装的稳定版，1.85+）
- SQLite 开发头文件与库（sqlx 未开启 `bundled` feature，链接系统的 libsqlite3）：Debian / Ubuntu 安装 `libsqlite3-dev`，Fedora 安装 `sqlite-devel`，Arch 的 `sqlite` 包自带，macOS 随 Xcode Command Line Tools 提供
- 不需要 Node.js 或任何数据库服务

### 启动

```bash
cargo run
```

首次启动会自动创建 `learn-sql.db` 并写入示例数据（电商库：类别 / 商品 / 客户 / 订单 / 订单明细），然后打开 <http://localhost:3000>。

调整日志级别：

```bash
RUST_LOG=learn_sql=debug cargo run
```

### 重置数据库

部分练习会修改数据（扣库存、建索引、加列、插入测试数据）。想回到初始状态，删掉数据库文件后重启即可：

```bash
rm -f learn-sql.db learn-sql.db-shm learn-sql.db-wal
cargo run
```

## 使用指南

### 课程模式

1. 左侧选择一课，正文区阅读讲义（Markdown 渲染）。
2. 下方习题面板显示题目，点击「查看提示」可看提示；在编辑器里写 SQL，点「提交答案」或按 `Ctrl / Cmd + Enter`。
3. 判题通过显示 ✅；未通过会并排展示你的结果与预期结果，并给出提示与参考答案。

### 自由探索

顶栏切换到「自由探索」，可以直接对示例库执行任何 SQL，顶部显示当前建表语句。支持一次执行多条用 `;` 分隔的语句（例如 `BEGIN; UPDATE ...; COMMIT;`），此时只返回累计的受影响行数。

### 判题规则

提交后，服务端在**同一个数据库**上分别执行你的 SQL 和参考答案，再按题目的 `validation` 类型比较：

| 类型 | 规则 | 适用场景 |
|------|------|----------|
| `RowCount` | 返回行数相同 | 结果依赖实时数据（PRAGMA、EXPLAIN、COUNT） |
| `ExactMatch` | 列名、行数、每行每个值完全相同（按顺序） | 结果唯一且确定的查询 |
| `Contains` | 参考答案的每一行都出现在你的结果中：按行比较每个值，不比较列名，忽略行顺序；列的数量与顺序要和参考答案一致 | 允许多返回行的聚合 / JOIN 查询 |

因为两侧都在实时数据库上执行，凡是**会改动数据**的练习请先在「自由探索」完成改动，再回到习题提交验证查询——每道题的提示里都写明了该提交哪条语句。

## 课程目录

| # | 课程 | 文档 | 练习重点 |
|---|------|------|----------|
| 1 | 连接池：数据库与 Axum 的桥梁 | [01-connection-pool.md](docs/lessons/01-connection-pool.md) | 统计、LIKE、PRAGMA |
| 2 | Repository 模式：隔离数据访问逻辑 | [02-repository-pattern.md](docs/lessons/02-repository-pattern.md) | 分页、参数化搜索、聚合 |
| 3 | 迁移管理：让 Schema 可追溯、可回滚 | [03-migrations.md](docs/lessons/03-migrations.md) | sqlite_master、建索引 |
| 4 | 类型安全：sqlx 编译期校验与 FromRow | [04-type-safety.md](docs/lessons/04-type-safety.md) | 指定列、LEFT JOIN 与 NULL |
| 5 | 事务：保证数据一致性的基石 | [05-transactions.md](docs/lessons/05-transactions.md) | 多语句事务、约束 |
| 6 | 错误处理：从 sqlx::Error 到 HTTP 响应 | [06-error-handling.md](docs/lessons/06-error-handling.md) | RowNotFound、UNIQUE、外键 |
| 7 | 测试策略：可复现的数据库测试 | [07-testing.md](docs/lessons/07-testing.md) | setup / teardown、完整性 |
| 8 | 查询优化：索引、EXPLAIN 与 N+1 | [08-query-optimization.md](docs/lessons/08-query-optimization.md) | EXPLAIN QUERY PLAN |
| 9 | Schema 演进：零停机变更策略 | [09-schema-evolution.md](docs/lessons/09-schema-evolution.md) | ALTER TABLE、回填 |
| 10 | 监控与运维：数据库可观测性 | [10-observability.md](docs/lessons/10-observability.md) | PRAGMA、聚合 |

示例数据库的表结构、关系图与全部示例数据见 [docs/database.md](docs/database.md)。

> 课程文档里每道题的参考答案放在 HTML 注释中，GitHub 渲染时默认隐藏（避免剧透）；在编辑器中打开文件或点击 **Raw** 即可查看。

## 项目结构

```
learn-sql/
├── Cargo.toml
├── migrations/
│   └── 001_init.sql           # 建表 + 示例数据（启动时自动执行）
├── docs/
│   ├── database.md            # 示例数据库说明
│   └── lessons/               # 课程文档（课程的唯一来源，编译期嵌入）
│       ├── 01-connection-pool.md
│       ├── ...
│       └── 10-observability.md
├── src/
│   ├── main.rs                # 入口：连接池、迁移、启动 HTTP 服务
│   ├── config.rs              # AppConfig（连接池 / 服务 / 日志配置）
│   ├── db.rs                  # 极简迁移器（执行 001_init.sql）
│   ├── lessons.rs             # 解析 docs/lessons/*.md → Lesson / Exercise
│   ├── models.rs              # API 请求 / 响应结构体
│   ├── eval.rs                # 执行 SQL 与判题
│   ├── repo.rs                # ProductRepo / CustomerRepo 示例实现
│   └── routes.rs              # Axum 路由与 handler
├── static/
│   ├── index.html             # 单页前端（含 Markdown 渲染器）
│   └── style.css
├── lessons/                   # SQL 完整教程（25 课 Markdown，面向 Rust 后端）
├── setup/                     # 教程示例库（shop）初始化脚本：SQLite / PostgreSQL / Docker 演练环境
├── rust-sqlx-demo/            # 教程 16/17 课配套项目（sqlx + SQLite）
└── rust-shop-api/             # 教程 20 课综合项目（Axum + sqlx REST API）
```

`rust-sqlx-demo/` 与 `rust-shop-api/` 是独立 crate（各自声明了 `[workspace]`），与根目录的平台 crate 互不干扰，需要进入各自目录单独 `cargo run`。

## API 一览

所有接口返回 JSON；`POST` 请求体为 `{"sql": "..."}`。

| 方法 | 路径 | 说明 |
|------|------|------|
| GET | `/api/lessons` | 课程列表（id、标题、概念、习题数） |
| GET | `/api/lessons/{lesson_id}` | 课程详情：Markdown 正文 + 习题（不含答案） |
| POST | `/api/lessons/{lesson_id}/exercises/{exercise_id}/submit` | 提交答案，返回是否通过、双方结果、提示 |
| POST | `/api/query` | 自由查询，返回列名、行数据、耗时 |
| GET | `/api/health` | 健康检查（执行 `SELECT 1`） |
| GET | `/api/stats` | 连接池状态与各表行数 |
| GET | `/api/config` | 当前配置 |
| GET | `/api/migrations` | `sqlite_master` 中的建表对象（数据库现状） |
| GET | `/*` | 由 tower-http 托管的 `static/` 前端资源 |

示例：

```bash
curl -s localhost:3000/api/lessons | jq '.[0]'
curl -s -X POST localhost:3000/api/query \
  -H 'content-type: application/json' \
  -d '{"sql":"SELECT name, price FROM products WHERE price > 5000"}' | jq
```

## 开发指南

### 构建与测试

```bash
cargo build        # 开发构建
cargo test         # 课程文档解析测试（格式校验）
cargo run          # 启动，默认 0.0.0.0:3000
```

### 新增一节课

1. 复制 `docs/lessons/` 中任意一篇，按顺序命名（如 `11-security.md`）。
2. 修改第一行 `# 标题` 和 `> **概念**：xxx`，正文随意，习题按下面的格式写。
3. 在 `src/lessons.rs` 的 `LESSON_SOURCES` 末尾追加一行 `include_str!`。

`cargo test` 会检查新文档能正确解析、习题编号连续、答案没有泄漏到正文。

### 编写习题

每道题的格式如下，解析器（`src/lessons.rs` 中的 `parse_exercise`）只认这几个标记：

```markdown
### 练习 1：习题标题

题目描述（支持 Markdown 粗体、行内代码）。

> 💡 **提示**：提示文字，可以多行，续行以 > 开头。

<!--
validation: RowCount
expected_sql: SELECT ...（单行）
-->
```

- `validation` 取 `RowCount` / `ExactMatch` / `Contains` 之一。
- 会改动数据的题，请在描述里说明"先在自由探索执行 xxx，再在此提交验证查询"。
- 用 `IF NOT EXISTS` 等手段让 DDL 类练习可重复执行。

### 修改示例数据

编辑 `migrations/001_init.sql`，然后删除 `learn-sql.db*` 并重启。迁移器只在 `products` 表为空时执行整个脚本，不会增量更新已有库。

### 前端渲染的 Markdown 子集

`static/index.html` 中的 `renderMarkdown` 是一个几十行的正则渲染器，支持 `##` / `###` / `####` 标题、`**粗体**`、`*斜体*`、行内代码、围栏代码块、表格、无序 / 有序列表、引用和分隔线。内嵌 HTML 会被转义后原样显示，所以课程文档请只用标准 Markdown 语法。

## 已知限制

- 单机学习用途：没有鉴权，`/api/query` 可以执行任意 SQL，**不要暴露到公网**。
- 平台按 SQL 的第一个关键字判断"查询"还是"执行"：以 `SELECT` / `WITH` / `VALUES` / `EXPLAIN` / `PRAGMA` 开头的走查询分支并返回行数据，其余走执行分支，只返回受影响行数。语句开头的注释也会影响判断，请勿在开头写注释。
- `RowCount` 只比较行数不比较内容，对普通查询偏宽松；这是为了容纳 PRAGMA / EXPLAIN 等输出不稳定的语句。
- 多条语句用 `;` 分隔一次执行时只返回累计受影响行数，不返回中间查询结果。其中 `BEGIN` / `COMMIT` / DDL 等非 DML 语句会沿用该连接上一条 DML 的 `sqlite3_changes()` 计数，所以累计值可能偏大，把它当作"语句成功执行"的信号即可。

---

## SQL 完整教程

> 25 课 · 从零到生产级：SQL 语言核心 → 事务与性能 → 数据建模 → Rust (sqlx / Diesel / SeaORM / Axum) 全栈实战 → 生产运维（权限 / 备份恢复）。
> 所有课程围绕一个统一的**电商示例数据库（shop）**展开，学完即可在真实后端项目中落地。

### 学习路线

```
阶段一：SQL 语言基础          阶段二：多表与进阶查询
┌──────────────────────┐    ┌──────────────────────┐
│ 00 环境搭建与示例库    │    │ 06 JOIN 多表查询      │
│ 01 SQL 与关系模型入门  │ ─▶ │ 07 子查询与 CTE       │
│ 02 SELECT 基础        │    │ 08 集合运算           │
│ 03 WHERE 过滤         │    │ 09 窗口函数           │
│ 04 函数与 CASE        │    └──────────────────────┘
│ 05 聚合与 GROUP BY    │
└──────────────────────┘
           │
           ▼
阶段三：写操作·事务·性能      阶段四：建模与数据库特性     阶段五：Rust 后端实战
┌──────────────────────┐    ┌──────────────────────┐   ┌──────────────────────┐
│ 10 DDL 建表与约束     │    │ 14 数据建模与范式     │   │ 16 Rust sqlx 入门    │
│ 11 DML 增删改         │ ─▶ │ 15 视图/序列/触发器/  │ ─▶│ 17 Rust sqlx 进阶    │
│ 12 事务与并发         │    │    JSON/全文搜索      │   │ 18 Diesel ORM        │
│ 13 索引与性能优化     │    └──────────────────────┘   │ 19 SeaORM            │
└──────────────────────┘                                │ 20 综合项目：        │
                                                        │    Axum REST API    │
                                                        └──────────────────────┘
```

### 目录

| # | 课程 | 主题 | 预计时长 |
|---|------|------|---------|
| 00 | [环境搭建与示例数据库](lessons/00-环境搭建与示例数据库.md) | SQLite / PostgreSQL 双环境、shop 库初始化 | 0.5h |
| 01 | [SQL 与关系模型入门](lessons/01-SQL与关系模型入门.md) | 表/行/列、主键、数据类型、SQL 分类 | 1h |
| 02 | [SELECT 基础](lessons/02-SELECT基础.md) | 投影、别名、DISTINCT、ORDER BY、LIMIT | 1.5h |
| 03 | [WHERE 过滤](lessons/03-WHERE过滤.md) | 比较与逻辑运算、IN/BETWEEN/LIKE、NULL 三值逻辑 | 1.5h |
| 04 | [函数与 CASE](lessons/04-函数与CASE.md) | 字符串/数值/日期函数、类型转换、CASE 表达式 | 2h |
| 05 | [聚合与 GROUP BY](lessons/05-聚合与GROUP-BY.md) | COUNT/SUM/AVG、分组、HAVING、常见统计套路 | 2h |
| 06 | [JOIN 多表查询](lessons/06-JOIN多表查询.md) | INNER/LEFT/RIGHT/FULL/CROSS/SELF JOIN | 2.5h |
| 07 | [子查询与 CTE](lessons/07-子查询与CTE.md) | 标量/列/表子查询、EXISTS、递归 CTE | 2.5h |
| 08 | [集合运算](lessons/08-集合运算.md) | UNION/INTERSECT/EXCEPT、比较规则 | 1h |
| 09 | [窗口函数](lessons/09-窗口函数.md) | OVER/PARTITION BY、排名、累计、移动窗口 | 2.5h |
| 10 | [DDL 建表与约束](lessons/10-DDL建表与约束.md) | CREATE TABLE、约束、ALTER、数据类型选择 | 2h |
| 11 | [DML 增删改](lessons/11-DML增删改.md) | INSERT/UPDATE/DELETE、UPSERT、RETURNING | 1.5h |
| 12 | [事务与并发](lessons/12-事务与并发.md) | ACID、隔离级别、锁、死锁、乐观并发 | 2h |
| 13 | [索引与性能优化](lessons/13-索引与性能优化.md) | B-tree 原理、EXPLAIN、慢查询优化清单 | 2.5h |
| 14 | [数据建模与范式](lessons/14-数据建模与范式.md) | ER 建模、1NF~3NF、反范式、典型设计模式 | 2h |
| 15 | [视图、序列、触发器、JSON](lessons/15-视图-序列-触发器-JSON.md) | VIEW、物化视图、TRIGGER、JSONB、全文搜索 | 2h |
| 16 | [Rust sqlx 入门](lessons/16-Rust-sqlx入门.md) | 连接池、query_as、参数绑定、迁移 | 2h |
| 17 | [Rust sqlx 进阶](lessons/17-Rust-sqlx进阶.md) | `query!` 编译期校验、事务、错误处理、连接池调优 | 2h |
| 18 | [Diesel ORM](lessons/18-Rust-Diesel.md) | Schema、CRUD、join、表达式树 | 2h |
| 19 | [SeaORM](lessons/19-Rust-SeaORM.md) | Entity、关系、ActiveModel、迁移 | 2h |
| 20 | [综合项目：Axum REST API](lessons/20-综合项目-Axum-REST-API.md) | 完整后端：路由/分层/事务/测试/迁移 | 4h |

**总计约 40 小时**。每课含：概念讲解 → 可运行示例 → 常见坑 → Rust 后端视角 → 练习题（附答案）。

#### 进阶专题（阶段五毕业后续读）

| # | 课程 | 主题 | 预计时长 |
|---|------|------|---------|
| 21 | [sqlx 深度剖析](lessons/21-sqlx深度剖析.md) | 四层架构、连接池内幕、`query!` 宏编译期魔法、语句缓存与流式查询 | 2h |
| 22 | [Diesel 深度剖析](lessons/22-Diesel深度剖析.md) | `table!` 宏展开、`.eq()` 约束链、GROUP BY 类型安全、表达式树 → SQL | 2h |

> 深入章节回答"为什么"：池为什么这样配、宏到底生成了什么、类型错误从哪读起——适合准备生产部署或技术选型答辩时精读。

#### 运维专题（上线前必读）

| # | 课程 | 主题 | 预计时长 |
|---|------|------|---------|
| 23 | [DCL 权限管理](lessons/23-DCL权限管理.md) | GRANT/REVOKE、最小权限、默认权限陷阱、RLS、报错速查、sqlx 映射 | 1.5h |
| 24 | [备份与恢复](lessons/24-备份与恢复.md) | 误删/损坏/整库丢失的恢复演练、残留 WAL 陷阱、PITR、Rust 备份任务、事故 runbook | 2.5h |

> 补上 [01 课](lessons/01-SQL与关系模型入门.md) 分类表里的 **DCL**，以及「正常跑着出问题时把数据库救回来」。
> 动手环境用 Docker 一次性容器（PostgreSQL 15，无需 sudo）：`./setup/pg-docker.sh up`，详见 [23 课](lessons/23-DCL权限管理.md)。

### 环境要求

| 工具 | 用途 | 检查命令 |
|------|------|---------|
| SQLite ≥ 3.35 | 默认练习环境（零配置） | `sqlite3 --version` |
| PostgreSQL ≥ 14 | 进阶/生产环境（可选） | `psql --version` |
| Rust ≥ 1.75 | 阶段五实战 | `cargo --version` |
| Docker（可选） | 23/24 课 PG 演练环境（`./setup/pg-docker.sh`） | `docker --version` |

### 快速开始（3 步）

```bash
# 1. 初始化练习数据库（SQLite，生成 shop.db）
./setup/init.sh

# 2. 进入练习环境
sqlite3 shop.db

# 3. 验证数据
SELECT COUNT(*) FROM products;   -- 应返回 24
```

> 想用 PostgreSQL？见 [00 课](lessons/00-环境搭建与示例数据库.md) 的 PG 初始化说明。

### 约定

- SQL 关键字大写（`SELECT`），表/列名小写蛇形（`order_items`），与 Rust 习惯一致。
- 金额一律用**整数分**存储（`price_cents`），避免浮点误差（[14 课](lessons/14-数据建模与范式.md) 讲原因）。
- 方言差异用标签标注：`-- PostgreSQL 专用` / `-- MySQL 专用` / `-- SQLite 专用`。
- 每课练习做完再看答案（`<details>` 折叠块）。

### Rust 后端 SQL 技术选型速查

| 方案 | 类型安全 | 异步 | 心智负担 | 适合场景 |
|------|---------|------|---------|---------|
| **sqlx** | 编译期 SQL 校验（`query!`） | ✅ tokio | 低 | 绝大多数后端（本教程主线） |
| **Diesel** | 最强（表达式树类型） | diesel-async | 高 | 复杂领域逻辑、纯同步代码 |
| **SeaORM** | 实体层（基于 sqlx） | ✅ | 中 | 喜欢 ActiveRecord 风格 |
| rbatis | 中 | ✅ | 低 | 从 Java/MyBatis 迁移 |

> 选型建议：**先用 sqlx 学透 SQL 本身**（本教程阶段一~四全是原生 SQL），再按需上 ORM。理解 SQL 的工程师用 ORM 才不会踩坑。
