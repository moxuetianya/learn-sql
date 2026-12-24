# 17 · Rust sqlx 进阶

> 本课目标：掌握 `query!` 宏的编译期校验与离线模式、错误处理体系、QueryBuilder 动态 SQL、迁移工作流、连接池调优。读完这课，你就能把 sqlx 用到生产级。

---

## 1. `query!` / `query_as!`：编译期连库校验

16 课的 `query_as::<_, T>` 是**运行时**映射（列名对不上 → 运行时错误）。宏版本在**编译时**连接 `DATABASE_URL`（读 `.env`）：

```toml
# .env
DATABASE_URL=sqlite://demo.db?mode=rwc
```

```rust
// query_as! 宏：SQL、列名、类型、可空性 全部编译期检查
let rows = sqlx::query_as!(
    Product,
    "SELECT id, name, price_cents, stock FROM products WHERE category_id = ?1",
    cat_id        // 参数直接逗号传，不用 .bind()
)
.fetch_all(&pool).await?;
```

把列名改错（`nmae`）→ **cargo build 直接失败**，并指出列不存在。类型对不上（`name` 绑给 `i64`）→ 编译失败。这就是"SQL 进入 Rust 类型系统"。

### 可空性标注：`"alias!"`

宏会自动推断 NULL 可能性，两种情况需要人工干预：

```rust
// ① 表达式宏推断不出（如 SUM 对空集返回 NULL）→ 自动 Option<f64>，没问题
let s = sqlx::query!("SELECT AVG(price_cents) a FROM products WHERE id = -1")
    .fetch_one(&pool).await?;       // s.a: Option<f64> = None

// ② 你【确定】非空但宏推成 Option（如 COUNT(*) 永远有值、COALESCE 过的列）
//    用 "alias!" 断言非空：
let s = sqlx::query!(
    r#"SELECT COUNT(*) AS "cnt!", COALESCE(SUM(stock),0) AS "total!" FROM products"#
)
.fetch_one(&pool).await?;           // s.cnt: i64（不再是 Option）
```

规则：SQLite 的 `COUNT(*)` 等聚合常被推成可空，加 `!` 断言要**有依据**——SUM/AVG 在空表时真是 NULL，别乱加。

### 运行时拼接的 SQL 不能用宏

宏参数必须是编译期常量字符串。需要动态拼（分页、动态排序、可选筛选）→ 用下一节 QueryBuilder。

### 1.1 四个 API 的区别：`query` / `query_as` / `query!` / `query_as!`

两组对比：运行期版（不校验 SQL，返回类型/映射方式不同）与宏版（编译期连库校验，输出类型来源不同）。

```rust
// query：返回数据库原始 Row，手动取列
let row = sqlx::query("SELECT id, username FROM users WHERE id = ?")
    .bind(id).fetch_one(&pool).await?;
let name: String = row.try_get("username")?;

// query_as：返回你指定的 FromRow 类型，自动整行映射
#[derive(sqlx::FromRow)]
struct User { id: i64, username: String }
let user: User = sqlx::query_as::<_, User>("SELECT id, username FROM users WHERE id = ?")
    .bind(id).fetch_one(&pool).await?;

// query!：匿名结构体，字段名 = 查询输出列名，类型/可空性由数据库推导
let user = sqlx::query!("SELECT id, username FROM users WHERE id = ?", id)
    .fetch_one(&pool).await?;
println!("{} {}", user.id, user.username);

// query_as!：使用你显式定义的 struct（不经过 FromRow，宏展开成 struct 字面量）
#[derive(Debug)]
struct Account { id: i64, username: String }
let user = sqlx::query_as!(
    Account, "SELECT id, username FROM users WHERE id = ?", id
).fetch_one(&pool).await?;

// 单列值：query_scalar / query_scalar!
let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users")
    .fetch_one(&pool).await?;
```

| API | 编译期检查 | 输出类型 | 映射机制 | 典型用途 |
|---|---|---|---|---|
| `query` | 无 | 原始 Row | 手动 `try_get("col")` / `get(0)` | 临时查询、动态取列 |
| `query_as` | 无 | 你指定的 `O: FromRow` | `FromRow` trait（支持 `rename`/`default`/`skip`、按位置元组） | 常规业务查询但无编译期 SQL 校验 |
| `query!` | 有 | 匿名 struct | 宏按列名生成字段 | 函数内临时查询、快速原型 |
| `query_as!` | 有 | 具名 struct / 元组 | 宏展开 struct 字面量（**不使用 `FromRow`**） | 返回命名类型的业务查询（最常用） |
| `query_scalar` / `query_scalar!` | 后者有 | 单列值 | — | `COUNT(*)`、单字段 |

`query!` 与 `query_as!` 的关键差异：

- **`query!`**：不用定义结构体，列名自动成为字段；但匿名类型无法方便地命名/作为函数返回值，适合函数内用完即走。
- **`query_as!`**：使用具名 struct，可跨函数返回；额外在编译期校验 **SQL 输出列 ↔ struct 字段**（列名匹配、顺序无关、不能多列或少字段、字段类型必须对应）；可空列字段必须写 `Option<T>`（或用 `as "col!"` 断言非空）；**不要求实现 `FromRow`**——与运行期 `query_as::<_, User>` 不同，后者走 `FromRow`，列名/类型问题到运行时报错。
- 两者底层执行语义一致（`fetch_one`/`fetch_optional`/`fetch_all`、参数绑定、`.bind` 与宏参数），共享受 `DATABASE_URL`/`.sqlx/` 离线缓存约束。
- 宏参数必须是编译期常量字符串；动态 SQL（筛选/排序/分页）只能走 QueryBuilder 或运行期 `query_as` + `.bind()`。

### 1.2 编译期安全的维度与边界

“编译期安全”不是单一指标，拆成几个维度看：

| 维度 | diesel（DSL + schema.rs） | sqlx 宏 `query!/query_as!` | sqlx 运行期 API / QueryBuilder | SeaORM |
|---|---|---|---|---|
| 查询表达式类型安全 | ★★★ 表达式对照 `schema.rs` 静态校验，不连库 | —（不拼表达式） | 无 | ★★ 列枚举/部分泛型类型，拼装多为运行期 |
| SQL 语法/列/类型/可空性 对照真实 schema | ★★ DSL 构造保证，不校验任意 SQL；`sql_query` 无校验 | ★★★ 编译期连真实库 prepare，校验 SQL、列、绑定参数类型、输出类型、可空性 | 无 | 实体/模型字段靠 SQL，构建器不校验真实 schema |
| 覆盖范围 | 所有 DSL 查询；退回 `sql_query` 失效 | 仅宏版查询；运行期 `query_as`/`QueryBuilder` 不受保护 | 无 | 取决于 entity query；raw SQL 无 |
| 是否需要外部数据库 | 否，靠提交的 `schema.rs` | 需要编译期库或 `.sqlx/` 离线缓存 | 否 | 否（实体需与库同步） |
| 漂移风险 | `schema.rs` 与真实库不同步 → 编译过、运行错 | `.sqlx` 缓存或编译时库版本过期 → 编译过、运行错；CI 用 `cargo sqlx prepare --check` 守门 | 运行期才暴露 | entity 与库可能不同步 |

sqlx 宏强在**直接拿真实数据库 prepare 编译期 SQL**，能挡住语法错、表/列名错、输出与参数类型不匹配、可空性（推导成 `Option<T>`）；前提是迁移已应用到开发库或 CI 临时库。它有三个边界：

1. **只覆盖宏版查询**：`query_as::<_, T>`、`query`、`QueryBuilder` 都不校验；动态筛选/排序只能用 QueryBuilder，这部分退回运行期。宏用得越全，整体保障越高。
2. **校验的是编译时 schema 快照**：发布后库结构被误改，或 `.sqlx/` 没随 SQL/迁移更新，编译能过但运行时报错；CI 流程：起临时库 → 跑迁移 → `cargo sqlx prepare --check` → `SQLX_OFFLINE=true cargo build`。
3. **只校验 SQL 与类型，不校验运行时数据问题**：唯一约束、CHECK、死锁、空结果、业务逻辑错误，diesel 和 sqlx 都要运行时才发现。

综合结论（前提：迁移已应用/缓存同步）：**diesel DSL（静态全覆盖）≈ sqlx 宏（真实 SQL 全覆盖，但仅限宏查询）> SeaORM**。真正决定安全性的不是选哪个库，而是用法：sqlx 尽量把静态查询写成宏并守住 `.sqlx` 缓存，diesel 守住 `schema.rs` 同步，两边都不让 dynamic/raw SQL 绕过检查。

## 2. 离线模式：CI 不连库也能编译

CI/构建机没有数据库怎么办？`cargo sqlx prepare` 把所有宏的校验结果缓存到 `.sqlx/` 目录：

```bash
cargo install sqlx-cli --no-default-features --features sqlite
cargo sqlx prepare      # 生成 .sqlx/query-*.json，提交到 git
```

CI 里设 `SQLX_OFFLINE=true`（或默认检测到 `.sqlx/` 目录自动离线），编译不再连库。**团队规范：改了 SQL 就重新 prepare 并提交**，否则 CI 与本地行为不一致。

## 3. 错误处理：sqlx::Error 家族

```rust
match sqlx::query("INSERT INTO users (username) VALUES (?1)")
    .bind("alice")                       // 已存在（UNIQUE）
    .execute(&pool).await
{
    Ok(_) => Ok(()),
    Err(e) => match e {
        sqlx::Error::Database(db) => {
            // db.code(): '23505' (PG unique_violation) / 2067 (SQLite UNIQUE)
            // db.constraint(): 'users.username' / 'sqlite_master.users.username'
            match db.constraint().map(str::to_string).as_deref() {
                Some(c) if c.ends_with("username") => Err(AppError::UsernameTaken),
                _ => Err(e.into()),
            }
        }
        sqlx::Error::RowNotFound => Err(AppError::NotFound),
        sqlx::Error::PoolTimedOut => Err(AppError::Busy),      // 池耗尽（§6）
        _ => Err(e.into()),
    }
}
```

生产分层建议（Axum 项目实战见 20 课）：

```
sqlx::Error                        → thiserror 包一层 AppError（Db(#[from] sqlx::Error)）
Database{constraint} + 错误码映射   → 业务错误（UsernameTaken / OutOfStock / ...）
RowNotFound                        → 404
PoolTimedOut / PoolClosed          → 503 + 告警（池配置或泄漏）
```

PG 约束错误码速查：`23505` unique、`23503` foreign_key、`23514` check_violation、`40P01` deadlock、`40001` serialization_failure（重试！）。

### 死锁/序列化冲突重试封装

```rust
async fn with_retry<T, F, Fut>(pool: &SqlitePool, mut f: F) -> anyhow::Result<T>
where F: FnMut() -> Fut, Fut: std::future::Future<Output = anyhow::Result<T>> {
    for attempt in 0..3 {
        match f().await {
            Err(e) if is_retryable(&e) => {
                tokio::time::sleep(std::time::Duration::from_millis(50 * (attempt + 1))).await;
                continue;
            }
            other => return other,
        }
    }
    anyhow::bail!("重试次数耗尽")
}

fn is_retryable(e: &anyhow::Error) -> bool {
    matches!(
        e.downcast_ref::<sqlx::Error>(),
        Some(sqlx::Error::Database(db))
            if matches!(db.code().as_deref(), Some("40001") | Some("40P01"))
    )
}
```

## 4. QueryBuilder：动态 SQL 的正确姿势

列表页 `?min=&max=&cat=&q=&sort=&page=` 这类需求，宏帮不了你。`QueryBuilder` 保证**只有值是绑定的，结构是你拼的**：

```rust
use sqlx::{QueryBuilder, Sqlite};

let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new(
    "SELECT id, name, price_cents, stock FROM products WHERE 1=1");

if let Some(min) = filters.min {
    qb.push(" AND price_cents >= ").push_bind(min);
}
if let Some(max) = filters.max {
    qb.push(" AND price_cents <= ").push_bind(max);
}
if let Some(cat) = filters.cat {
    qb.push(" AND category_id = ").push_bind(cat);
}
if let Some(q) = &filters.q {
    qb.push(" AND name LIKE '%' || ").push_bind(q).push(" || '%'");
}
// 排序方向来自枚举白名单（16 课 §6），不能绑定也不允许用户裸传
let ord = match filters.sort { Sort::Price => "price_cents", Sort::New => "created_at" };
qb.push(" ORDER BY ").push(ord).push(" DESC LIMIT ? OFFSET ?");
qb.push_bind(per_page).push((page - 1) * per_page);

let rows: Vec<Product> = qb.build_query_as().fetch_all(&pool).await?;
```

配套的**计数查询**（分页要 total）可以复用：

```rust
let mut qc: QueryBuilder<Sqlite> = QueryBuilder::new(
    "SELECT COUNT(*) FROM products WHERE 1=1");
// ...同样的 if let push_bind ...
let (total,): (i64,) = qc.build_query_as().fetch_one(&pool).await?;
```

> 抽象建议：把 WHERE 片段构造封装成 `fn push_filters(qb: &mut QueryBuilder<DB>, f: &Filters)`，主查询与计数查询复用，避免两处漂移。

### 4.1 `query_as` 与 `QueryBuilder` 怎么选

先澄清一个常见误解：**`query_as`（运行期函数版）同样支持 `.bind()`**，返回的也是 `QueryAs` 执行器：

```rust
let user: Option<User> = sqlx::query_as("SELECT * FROM users WHERE id = ?")
    .bind(id)
    .fetch_optional(&pool)
    .await?;

let rows: Vec<Product> = sqlx::query_as(
    "SELECT id, name, price_cents FROM products WHERE category_id = ? AND price_cents >= ?",
)
.bind(cat_id)
.bind(min_price)      // 顺序与占位符一致（SQLite/MySQL `?`，PG `$1,$2`）
.fetch_all(&pool)
.await?;
```

两者的本质区别不是"能不能绑参数"，而是 **SQL 文本是静态固定还是运行时拼接**：

| 维度 | `query_as` / `query_as!` | `QueryBuilder` |
|---|---|---|
| SQL 是否固定 | 固定（字面量） | 运行时拼装 |
| 编译期校验 | `query_as!` 有；`query_as` 无 | 无 |
| 参数绑定 | `.bind()` / 宏参数 | `push_bind()` |
| 动态条件/排序/批量插入 | 不方便，容易退化成 `format!` 拼串（注入风险） | 强项 |
| 拼接逻辑与绑定顺序 | 手写，需人工对齐 | `push` + `push_bind` 天然同步 |
| 预编译语句/计划缓存 | 固定 SQL 复用最好 | SQL 形状多则缓存命中差 |
| 可读性与 review | 直接 | 需追踪分支拼出的完整 SQL |
| 分页计数复用 | SQL 要复制 | 过滤构造可复用 |

选型：

- **固定 SQL** → 优先 `query_as!` 宏（编译期校验），其次 `query_as` + `.bind()`；
- **SQL 结构本身会变**（可选筛选、动态排序、批量插入、动态 `IN`）→ `QueryBuilder`；
- 只有单个可选条件时，静态 SQL + 技巧（如 `($1 IS NULL OR col = $1)`）往往比动态拼接更简单、缓存更友好；
- `QueryBuilder` 里 `push()` 的只能是受控片段/白名单标识符（`ORDER BY` 列名、`ASC/DESC` 不能绑参），值一律 `push_bind()`；
- 不管哪种 API，运行期都是同一套绑定协议；`query_as` 和 `QueryBuilder` 都不做编译期校验，列名/类型写错都是执行时报错。

### 4.2 分页性能：`OFFSET` 与 keyset 游标

上面 QueryBuilder 示例用的是 `LIMIT ? OFFSET ?`，小数据够用，浅分页也没问题；但深分页会随 offset 线性变慢，需要理解成本：

| 方式 | SQL 形态 | 有匹配索引时成本 | 深分页 | 跳页 |
|---|---|---|---|---|
| `OFFSET/LIMIT` | `ORDER BY ... LIMIT 20 OFFSET 100000` | `O(offset + limit)`：B+ 树定位 `O(log N)` 后仍要沿索引数过/跳过 offset 条 | 慢（线性） | 支持 |
| keyset / cursor | `WHERE (sort_key, id) < (?, ?) ORDER BY sort_key, id LIMIT 20` | `O(log N + limit)`：索引定位起始点 + 顺序读 limit 条 | 与页深无关 | 不支持任意跳页 |
| 无匹配索引 | 任意 | 全表扫 + 排序 `O(N log N)` / top-N `O(N)` | 很慢 | 支持但慢 |
| 精确 `COUNT(*)` | `SELECT COUNT(*) ...` | `O(N)`（index-only scan 仍是遍历索引） | — | — |

要点：

- **keyset 游标分页**不是数据库 `DECLARE CURSOR`，而是把上一页最后一行的排序键值作为游标传回：

```sql
-- 第一页：SELECT id, name, created_at FROM products ORDER BY created_at DESC, id DESC LIMIT 20
-- 下一页：
SELECT id, name, created_at
FROM products
WHERE (created_at, id) < ('2026-12-20 10:00:00', 12345)
ORDER BY created_at DESC, id DESC
LIMIT 20;
```

- 排序键必须**稳定且唯一**：用 `(created_at, id)` / `(price_cents, id)` 这类复合游标；只按非唯一列排序会漏行/重行；
- 必须有与 `WHERE + ORDER BY` 列顺序匹配的复合索引（如 `(created_at DESC, id DESC)`），否则仍退化为全表扫+排序，不是 `O(log N)`；非覆盖索引还要回表随机 IO，可用覆盖索引缓解；
- `log N` 是 B+ 树深度，通常很小（百万行 3~4 层）；真正容易忽略的是**深 offset 的线性跳过**、**没有匹配索引**、**`COUNT(*)` 线性成本**、更多索引带来的写入/存储开销；
- 深分页接口建议：不返回精确 total（用 `LIMIT n+1` 判断是否还有下一页、缓存/近似估算 total）、深翻页改 keyset、`EXPLAIN ANALYZE`（13 课）验证计划；分页参数要限制 `per_page` 上限（20 课 §5）；
- keyset 分页的取舍：不能随机跳页（适合加载更多/无限滚动）、翻页期间数据变动得到的是当前数据的稳定切片而非事务级快照、游标需编码/签名防止篡改。

## 5. 迁移工作流：sqlx migrate

### 5.1 为什么需要迁移工作流

没有迁移时，加一张表 / 加一列往往变成"手工连库跑 SQL"：本地、测试、生产各跑一次且细节不同；没人能回答"这个库是什么版本"；上线先发代码还是先改库靠口头约定；回滚时代码回去了 schema 却变了；多人同时改 `init.sql` 合并冲突；种子数据混在 DDL 里，生产根本不能执行。

迁移工作流把 **schema 也当版本化代码**：

```
代码仓库（期望状态）  ──迁移文件序列──▶  数据库（实际状态）
   某次提交的代码        0001 → 0002 → 0003        _sqlx_migrations 记录"跑到哪了"
```

- 一个变更一个带版本号的文件，按版本号升序**可重放**：空库一路跑到最新 = 完整结构；
- 每条迁移执行后记账，工具据此判断哪些没跑、历史是否被改；
- 效果：环境一致（多环境重放同一序列）、可追溯/可审计（git 历史 + 表记录）、可自动化（进 CI/CD）、可协作（文件级变更、合并友好）、可回滚（可逆迁移或反向迁移）、新人/新环境一条命令拉起。

### 5.2 文件命名与 `_sqlx_migrations`

```
migrations/
├── 0001_init_shop.sql              # 单向迁移（默认不可 revert）
├── 0002_create_coupons.sql
├── 0003_add_coupon_to_orders.up.sql      # 可逆迁移：add -r 生成
└── 0003_add_coupon_to_orders.down.sql
```

- 文件名格式 `<数字版本号>_<描述>.sql`（可逆为 `.up.sql`/`.down.sql`），**按版本号数值升序**执行，不是按文件名；版本号重复直接报错。序号和学习项目够用，多人协作推荐时间戳避免撞号。
- **记账表就在目标数据库里**（SQLite 在 `demo.db`，PG 在 `public._sqlx_migrations`），不是仓库文件：

```sql
CREATE TABLE IF NOT EXISTS _sqlx_migrations (
    version        BIGINT PRIMARY KEY,   -- 文件前缀，0001 → 1
    description    TEXT NOT NULL,        -- 文件名描述
    installed_on   TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
    success        BOOLEAN NOT NULL,
    checksum       BLOB NOT NULL,        -- 整个 .sql 的 SHA-384
    execution_time BIGINT NOT NULL       -- 纳秒；-1 表示事务提交后未回填
);
```

```bash
sqlite3 rust-sqlx-demo/demo.db \
  "SELECT version, description, success, hex(substr(checksum,1,8)), execution_time FROM _sqlx_migrations;"
```

### 5.3 一次 `migrate run` 做了什么

1. 确保 `_sqlx_migrations` 存在；
2. **拿迁移锁**：PG advisory lock / MySQL `GET_LOCK`，多实例并发只有一个真正执行，其余等待；SQLite 没有独立锁，靠单写者 + 事务，多进程并发可能 `SQLITE_BUSY`（配 `busy_timeout`）；
3. 读取已应用 `(version, checksum)` 与迁移列表比对：
   - 文件内容变了 → **checksum mismatch，拒绝执行**；
   - DB 里有但迁移集合里找不到（二进制比库旧）→ missing migration 报错；
   - pending 的按版本号执行，已应用跳过；
4. 每条迁移**默认与记账写入在同一事务**提交（DDL + `INSERT INTO _sqlx_migrations` 原子），避免执行成功却没记账导致重复执行；
5. 失败留下 `success = false`（dirty migration），下次会报错，需人工确认库状态，不要盲目重试；
6. 例外：文件**最开头**写 `-- no-transaction` 可脱离事务（PG 的 `CREATE INDEX CONCURRENTLY` 等必须这样）。

### 5.4 命令与两种接入方式

```bash
# 安装 sqlx-cli（只装 SQLite 后端）
cargo install sqlx-cli --no-default-features --features sqlite

cd rust-sqlx-demo        # 读取 .env 的 DATABASE_URL
cargo sqlx migrate add create_coupons   # 生成 migrations/<版本>_create_coupons.sql
cargo sqlx migrate add -r add_coupons   # 可逆：生成 .up.sql / .down.sql
cargo sqlx migrate run                  # 执行未跑过的迁移
cargo sqlx migrate info                 # 已应用 / 待执行
cargo sqlx migrate revert               # 回滚最近一个可逆迁移（删 up 记录、跑 down）
```

> 网上说"同一文件用 `-- migrate:down` 写回滚"是 goose/Flyway 约定，sqlx 不支持；sqlx 只认 `.up.sql`/`.down.sql` 成对文件。且 revert 仅开发/应急方便，生产回滚优先"前向修复 + 向后兼容的旧代码"。

```rust
// 方式 A：编译期内嵌——SQL 与 checksum 编进二进制，部署自包含，启动即迁移
sqlx::migrate!("./migrations").run(&pool).await?;
```

- `migrate!()` 是**编译期宏**：改完迁移必须重新 `cargo build`，运行期不读源目录；
- 想运行期加载目录可用 `migrate::Migrator::new(Path::new("./migrations")).await?`（容器带目录时）；
- **方式 B（生产常见）**：部署流水线显式 `sqlx migrate run`（独立账号有 DDL 权限、可审批/重试），应用启动只校验版本（比对新二进制迁移版本与 `_sqlx_migrations`，或只读跑 `run()` 做 checksum/missing 校验，无 pending 时几乎零开销）。理由：迁移放进应用启动会让启动时间不可控、失败变崩溃重启循环、应用账号常不愿给 DDL 权限。单实例小项目用方式 A 完全够用。

### 5.5 开发时写错迁移怎么调试

分阶段：**本地未合并 = 草稿，随便改删重置**；**已合并/已应用到共享环境 = 冻结，只增不改**。

```bash
# ① 最干脆：删开发库从零重放（同时验证迁移链可重放）
rm -f rust-sqlx-demo/demo.db*
cargo run
# ② sqlx-cli 重置（毁灭性，仅开发库）
sqlx database reset -y
# ③ 可逆迁移：改 up/down 后 revert/run
cargo sqlx migrate revert && cargo sqlx migrate run
# ④ 独立临时库验证，不污染主库
cargo sqlx migrate run --database-url "sqlite:///tmp/mig-test.db?mode=rwc"
```

- 已应用文件被改报 checksum mismatch：开发库删库重跑或 revert 后改；共享/生产新增迁移修正（fix-forward）。
- 失败留下 dirty 记录时先查库状态，本地删库最省事。
- 除了"空库重放"，再拷一份**接近线上的旧库**验证升级路径；CI 里从空库跑全部迁移能抓住依赖本地手工状态的迁移。
- 别只把 SQL 粘进 `psql`/`sqlite3` 验证——事务包装、`PRAGMA`、`-- no-transaction` 只有走迁移器才一致。

### 5.6 常见场景写法

| 场景 | 要点 |
|---|---|
| 新增表 | `CREATE TABLE IF NOT EXISTS ...`，一个迁移一个主题 |
| 加列 / 加索引 | 新列可空或带默认值（旧代码插入不受影响）；PG 大表 `CREATE INDEX CONCURRENTLY` + `-- no-transaction`；SQLite 不支持 `ADD COLUMN IF NOT EXISTS`，用 `PRAGMA table_info` 或依赖迁移系统只跑一次 |
| 数据回填 | 小表可直接 SQL；大表分批提交，别长事务锁表 |
| 重命名 / 改类型 / 删列 | **expand-contract**：加新列 → 双写 → 回填 → 只读写新列 → 删旧列，每步独立迁移+独立发布，滚动发布期新旧实例都能跑；SQLite 改约束要 12-step 重建表 |
| 约束变更 | 先清脏数据 → 加 `NOT NULL`/`UNIQUE`/外键；PG 可 `DROP/ADD CONSTRAINT`，SQLite 常需重建 |
| 种子数据 | 与 schema 迁移分开；仅必须存在的系统数据进迁移并用 `ON CONFLICT DO NOTHING` |
| 多环境 / 测试 | 同一套迁移换 `DATABASE_URL`；集成测试空库跑全链验证可重放 |
| 外部/旧系统导入 | 见下节 |

### 5.7 从旧系统导入数据

区分 **schema 迁移** 和 **数据导入 / ETL**：大规模导入不建议塞进日常迁移链（写死文件路径、二进制内嵌失效、长事务占迁移锁），更稳的是"迁移建表 + 独立 ETL 任务一次性导入"。

- **小规模一次性**可直接写迁移：SQLite `ATTACH DATABASE 'legacy.db' AS legacy; INSERT INTO users ... SELECT ... FROM legacy.users ... ON CONFLICT DO NOTHING;`；PG 用 `\copy`（客户端本地文件）灌进 staging 表再 `INSERT ... SELECT` 转换。
- **大规模/复杂转换**：先跑 schema 迁移（可加 `staging_*` 表）→ 导入原始数据 → 转换写入正式表（字段映射、枚举归一化、时区、单位如元→`price_cents`、旧 ID→新 ID 映射、按外键顺序插）→ **分批 + 幂等**（唯一键 + `ON CONFLICT`，失败可重跑）→ 校验行数/金额汇总/约束 → 切流量。
- 旧系统 dump 常含个人信息，不要提交 git。

**如何防止 ETL 出错**：结论是**备份必须做，但只靠备份不够**——备份是最后兜底，真正防错靠"副本演练 → staging → 分批幂等 → 自动对账 → 可只清理本次导入"。

1. **导入前备份并验证可恢复**（未验证过的备份不算备份）：SQLite 用 `sqlite3 app.db ".backup 'app-backup.db'"`（避免直接拷正在写的 WAL 库）；PG `pg_dump -Fc` / 快照 / PITR；MySQL `mysqldump --single-transaction` / 快照。备份放导入账号删不掉的位置，并记录基线（行数、金额汇总、最大 ID）。注意恢复大库很慢且会丢恢复窗口内的新写入，所以尽量把错误影响限制在本次导入数据内。
2. **先 profiling 再写脚本**：统计空值、重复、非法枚举、越界、时间戳单位（秒/毫秒）、金额单位（元/分）、孤儿外键；明确字段映射与脏数据处置（丢弃并记录 / 落错误表 / 中止）。源数据原样进 `staging_*` 表，转换逻辑与源数据解耦；用 `id_map(entity, old_id, new_id)` 保留旧 ID 映射，外键靠它转换。
3. **在接近生产的副本上演练**：全流程跑通 + 随机/全量字段比对 + 聚合对账（行数/金额/分组计数），并故意跑两遍验证幂等；测耗时与批大小。
4. **执行阶段**：分批事务（1k~1w 行/批，避免长事务锁表）；幂等写入（唯一键 + `ON CONFLICT DO NOTHING/UPDATE`，或 `import_run_id`；禁止无唯一键裸 `INSERT`）；按外键顺序且批内有序；用 `import_batches(run_id, entity, cursor, status, rows, error)` 记录进度以断点续跑；导入期间控制应用并发写（低峰只读窗口/双写容忍空值）；脚本启动断言目标库与环境标识（如要求 `ALLOW_IMPORT=true` 才允许对生产跑）；每批日志+失败自动停止；复杂转换拆小步骤并写单元测试。
5. **导入后自动对账（不通过不算完成）**：行数/金额/数量汇总对比源与目标；按旧 ID 映射抽样或全量字段对比；约束与孤儿检查（SQLite `PRAGMA foreign_key_check`，或 LEFT JOIN 查 NULL）；PG 跑 `ANALYZE` 更新统计信息。
6. **出问题的回退顺序**：小范围错 → 修脚本按 `run_id`/旧 ID 映射清理或覆盖重跑；大面积脏数据 → 只清本次导入涉及的表/行（目标表通常是新表，失败可 `TRUNCATE` 重来）；最坏 → 停写并从备份/快照恢复（注意补恢复窗口内的增量写入）。
7. **最佳结构**：目标表是全新表时最安全（导入失败直接清空重来）；最危险的是就地向已有生产表灌数据/改结构，必须先 expand（加新表/新列）+ 回填，而不是直接改。流程模板：记录基线+备份 → 源数据进 staging → 副本演练通过 → 必要只读窗口 + 迁移建表 → 分批导入+转换 → 对账校验 → 抽样复核/切流量 → 观察期后归档旧数据。

### 5.8 部署时迁移是发布的一部分

迁移脚本与代码是同一版本化制品：内嵌方式随二进制发布；外部方式随发布包/镜像由流水线执行。推荐流水线：

```
构建 → 测试(空库跑迁移) → 备份生产库 → sqlx migrate run → 滚动部署应用 → 冒烟测试
```

- 代码版本 ↔ 数据库版本必须对齐：流水线跑迁移用独立 DDL 账号/Job（K8s Job 或 initContainer）；应用启动只校验版本。
- **向后兼容**：滚动发布期间旧实例还在跑，先加列不立刻删列/加严格约束（expand-contract）。
- **回滚**：优先代码回滚 + 前向修复迁移；`revert` 少用于生产；发布前备份（SQLite 拷贝/`.backup`，PG 快照）。
- 大迁移拆出发布路径单独跑，避免部署超时锁表。

> 常见坑补充：改了迁移文件没重新编译、改历史迁移导致 checksum 不一致、同版本号文件并存、`-- no-transaction` 没放文件最开头、迁移依赖本地手工状态。

## 6. 连接池调优与泄漏排查

```rust
let pool = SqlitePoolOptions::new()
    .max_connections(8)                        // 上限：SQLite=写串行，1~核数即可；
                                               // PG 经验：(核心数*2)+有效磁盘数 起步，
                                               // 大项目用 pgbouncer 池中间层
    .min_connections(2)                        // 预热，避免冷启动突发建连
    .acquire_timeout(Duration::from_secs(3))   // 拿不到连接最多等 3s → PoolTimedOut
    .idle_timeout(Duration::from_secs(600))
    .max_lifetime(Duration::from_secs(1800))   // 防止长命连接积累状态（PG 尤其重要）
    .connect_with(opts).await?;
```

池耗尽的常见原因排查：

1. **连接未归还/被长期占用**：`PoolConnection` 实现了 `Drop`，局部变量在提前 `return`、`?` 传播错误、panic、future 被取消、作用域结束时都会自动 drop 并归还连接池，**不需要为了 return 手动 `drop(conn)`**。真正的问题来自：
   - 把 `PoolConnection` 存进 `static`/全局缓存/长驻结构/后台任务，不 drop 就一直占着；
   - 显式 `conn.detach()` / `conn.leak()` 或 `std::mem::forget(conn)`（`leak` 会泄漏内存，正常业务别用）；
   - 不是泄漏但更常见：持有 `conn` 做长 await、外部 HTTP、循环里同时持有多个连接 → 连接被占满导致 `PoolTimedOut`；
   - `drop(conn)` 的正确用途是**提前归还**（比作用域结束更早），例如查询完、后面要 await 慢操作前先释放，或者循环里显式缩窄作用域；推荐 `fetch_*(&pool)` 直接传 `&Pool`，内部自动 acquire/归还；
   - `Transaction` 未 commit/rollback 离开作用域会自动 rollback 并归还连接，不会泄漏但语义要注意；
2. **慢查询占坑**：一个 5s 查询 × 并发 20 = 池 20 个连接全占 → EXPLAIN（13 课）；
3. **事务跨 await 挂太久**：`tx` 活着就占连接，事务里调外部 HTTP = 池慢慢干涸（12 课规范）。

```rust
let mut conn = pool.acquire().await?;
let rows = sqlx::query_as::<_, User>("SELECT ...").fetch_all(&mut *conn).await?;
drop(conn);                 // 后续有慢操作/长 await 时，提前归还连接
call_external_api().await;  // 避免连接被白白占用
```

```rust
let conn = pool.acquire().await?;
if bad {
    return Err(...);        // ✅ 局部变量离开作用域自动 drop → 归还连接池，无需 drop(conn)
}
```

监控：`pool.size()`（当前连接数）、`pool.num_idle()`（空闲数）打点上报。

## 7. 类型系统全景（PG 视角，SQLite 对照）

| SQL 类型 | PG Rust 映射 | SQLite 映射 |
|----------|--------------|-------------|
| INTEGER/BIGINT | i32/i64 | i64 |
| TEXT/VARCHAR | String | String |
| BOOLEAN | bool | bool |
| REAL/DOUBLE | f32/f64 | f64 |
| NUMERIC/DECIMAL | rust_decimal::Decimal（feature）| 不存在（用整数分）|
| TIMESTAMPTZ | chrono::DateTime\<Utc\>（feature）| String（ISO 文本约定）|
| DATE | chrono::NaiveDate | String |
| JSONB | sqlx::types::Json\<T\>（feature）| TEXT 存 JSON + json 函数 |
| UUID | uuid::Uuid（feature）| TEXT |
| BYTEA/BLOB | Vec\<u8\> | Vec\<u8\> |

feature 开关：`sqlx = { features = ["postgres", "chrono", "uuid", "rust_decimal", "json"] }`。

## 8. 常见坑

| 坑 | 说明 |
|---|---|
| **改了迁移文件没重新编译** | `sqlx::migrate!()` 是编译期宏，SQL 内容嵌在二进制里；改完迁移必须 `cargo build` 才生效（20 课实测踩坑）|
| CI 没有 DATABASE_URL 编译失败 | `cargo sqlx prepare` + 提交 `.sqlx/`，或 `SQLX_OFFLINE=true` |
| 宏里写动态 SQL | 宏只吃字面量；动态需求用 QueryBuilder |
| `"cnt!"` 乱加 | SUM/AVG 空集真返回 NULL；只有 COUNT(*)/COALESCE 才敢断言 |
| 迁移文件改历史 | 环境间 checksum 不一致直接报错；写新迁移纠正 |
| 事务里 await 外部 IO | 连接被占 → 池耗尽；事务只包 DB 操作 |
| min_connections > max_connections | 启动 panic；min ≤ max |
| PG 连接数暴涨 | 无池中间层时 max_connections 别照抄网上 100；用 (核×2)+磁盘起步压测 |

## 9. 练习

继续在 `rust-sqlx-demo` 里做：

1. 把 `src/basics.rs` 的某条查询改成 `query!` 宏版（注意 `.env` 与数据库存在），再故意把列名写错，`cargo build` 观察编译错误信息。
2. 给 `macros_demo.rs` 增加一个查询：每个分类的库存总值，`SUM` 用 `COALESCE` 包裹并用 `"total!"` 断言。
3. 实现 `list_products(pool, filters) -> (Vec<Product>, i64)`：min/max/cat/q 可选 + price/new 排序 + 分页，主查询与计数查询复用同一 `push_filters`。
4. 写 `create_user` 的完整错误处理：UNIQUE 冲突映射 `UsernameTaken`（用 `Database::constraint()` 判断）。
5. 压力测试池：写一个循环 50 个并发任务各 sleep 100ms 再查询的程序，把 `max_connections` 设为 4，观察 PoolTimedOut 出现的条件。

<details><summary>答案要点</summary>

```rust
// 2.
let rows = sqlx::query_as!(
    CatStock,
    r#"SELECT c.name AS category, COALESCE(SUM(p.stock), 0) AS "total!"
       FROM categories c LEFT JOIN products p ON p.category_id = c.id
       GROUP BY c.id, c.name ORDER BY total DESC"#
).fetch_all(pool).await?;

// 3. 骨架
fn push_filters(qb: &mut QueryBuilder<Sqlite>, f: &Filters) {
    if let Some(min) = f.min { qb.push(" AND price_cents >= ").push_bind(min); }
    if let Some(max) = f.max { qb.push(" AND price_cents <= ").push_bind(max); }
    if let Some(cat) = f.cat { qb.push(" AND category_id = ").push_bind(cat); }
    if let Some(q) = &f.q    { qb.push(" AND name LIKE '%' || ").push_bind(q).push(" || '%'"); }
}
// 主查询: QueryBuilder::new("SELECT id,name,price_cents,stock FROM products WHERE 1=1")
//   → push_filters → push ORDER/LIMIT/OFFSET → build_query_as
// 计数查询: QueryBuilder::new("SELECT COUNT(*) FROM products WHERE 1=1")
//   → push_filters → build_query_as::<(i64,)>

// 4.
match sqlx::query("INSERT INTO users (username,email) VALUES (?1,?2)")
    .bind(&u).bind(&e).execute(pool).await
{
    Ok(_) => Ok(()),
    Err(sqlx::Error::Database(db))
        if db.constraint().map(|c| c.ends_with("username")).unwrap_or(false)
        => Err(AppError::UsernameTaken),
    Err(e) => Err(e.into()),
}

// 5. 50 并发 × (100ms 持连接 + 查询)，max=4 → 约 50/4×100ms ≈ 1.25s 内完成则无超时；
//    把 acquire_timeout 降到 200ms 或把持连接时间加长 → 观察到 PoolTimedOut。
```
</details>

---

← 上一课：[16 · Rust sqlx 入门](16-Rust-sqlx入门.md) | 下一课：[18 · Diesel ORM](18-Rust-Diesel.md) · [返回目录](../README.md) · 配套代码：[`rust-sqlx-demo/`](../rust-sqlx-demo/)
