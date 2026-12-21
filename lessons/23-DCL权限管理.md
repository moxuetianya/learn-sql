# 23 · DCL 权限管理：GRANT / REVOKE 与最小权限

> 运维专题。前置：[10 课](10-DDL建表与约束.md)（DDL）、[12 课](12-事务与并发.md)。
> 本课目标：补上 [01 课](01-SQL与关系模型入门.md) 分类表里那句「生产环境 DBA 管」——**后端自己也得懂**。学完你能给应用配出「刚好够用」的数据库账号、读懂各种 `permission denied`，并知道为什么应用账号绝不能是超级用户。
>
> DCL 是 PostgreSQL / MySQL 的概念，SQLite 没有（见第 2 节）。动手环境一条命令（Docker，不需要 sudo、不碰本机 PG 服务）：
>
> ```bash
> ./setup/pg-docker.sh up             # 起 postgres:15-alpine 容器 learn-pg（端口 55432）+ 导入 shop 库
> ./setup/pg-docker.sh psql           # 以超级用户 postgres 进 shop 库
> ./setup/pg-docker.sh psql app_rw    # 以指定角色进（角色要先建好）
> ./setup/pg-docker.sh reset          # 演练做坏了：重置 shop 数据（保留已建角色）
> ./setup/pg-docker.sh down           # 练完删容器
> ```

---

## 1. 为什么后端要懂 DCL

数据库账号给多大权限，是应用安全的下限。**最小权限原则（Principle of Least Privilege）**：应用只要能干它该干的事——读写业务表，仅此而已。

三个真实场景，告诉你为什么这不是「DBA 的事」：

1. **SQL 注入**。哪怕只有一处字符串拼 SQL（`format!("... WHERE name = '{}'", input)`），攻击者的权限上限就是**应用账号的权限**。应用账号是 `app_rw`，他最多删业务表；是 `postgres` 超级用户，他就能读密码哈希、执行系统命令。
2. **代码 bug**。`DELETE FROM orders` 忘了 `WHERE`（11 课讲了三遍）——代码评审拦不住每一次。如果数据库层 `REVOKE DELETE ON orders`，这条语句**在数据库门口就被拒了**，一行都不会删。权限是最后一道防线。
3. **超级用户 = 操作系统 root**。PostgreSQL 的超级用户能 `COPY ... TO PROGRAM '...'` 执行任意 shell 命令，能读 `pg_authid` 里的密码哈希。给应用这个账号，等于把服务器交出去。

三层防线，层层独立：

| 层 | 手段 | 本教程 |
|---|---|---|
| 应用层 | 参数绑定、输入校验 | 16 课 |
| 数据库约束 | NOT NULL / CHECK / UNIQUE / 外键 | 10 课 |
| 数据库权限 | 账号、GRANT / REVOKE、RLS | **本课** |

---

## 2. SQLite：没有用户，也没有 GRANT

SQLite 是**进程内**数据库：没有服务端、没有账号体系。谁能打开 `.db` 文件，谁就能读写整个库——权限完全由**文件系统权限 + 进程身份**决定。

能做的近似有两招：

```sql
-- 只读连接（URI 参数）
sqlite3 'file:shop.db?mode=ro'

-- 或者：连接后打开只读开关
PRAGMA query_only = ON;
INSERT INTO categories (name) VALUES ('x');
-- Error: attempt to write a readonly database (8)
```

两种方式下 `INSERT` / `UPDATE` / `DELETE` / `VACUUM` 都会报 `attempt to write a readonly database (8)`。

> 更细的授权有 C API `sqlite3_set_authorizer()` 回调（rusqlite 暴露为 `Connection::set_authorizer`，sqlx 没有），可以按「语句类型 + 表名」拦截——嵌入式场景一般用不上，这里知道存在即可。

**Rust（sqlx 0.8）里怎么用**：给报表/健康检查单独开一个只读池：

```rust
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use std::str::FromStr;

let ro = SqliteConnectOptions::from_str("sqlite://shop.db")?.read_only(true);
let ro_pool = SqlitePoolOptions::new().max_connections(1).connect_with(ro).await?;

// 写语句被拒：sqlx::Error::Database(e)，e.code() == Some("8")
// e.message() == "attempt to write a readonly database"
```

等价写法：`SqliteConnectOptions::from_str("sqlite://shop.db")?.pragma("query_only", "ON")`。
真要做到「不同表给不同账号」只有一条路：每个应用/角色用不同文件权限跑不同进程——或者换 PostgreSQL。

---

## 3. PostgreSQL 权限模型：三层 + 所有者 + PUBLIC

在 PG 里，一条 `SELECT * FROM products` 要依次过三关：

```
数据库 shop  --CONNECT-->  schema public  --USAGE-->  表 products  --SELECT-->  行（RLS 策略）
      ①                          ②                          ③                        ④
```

- ① `GRANT CONNECT ON DATABASE shop TO role`
- ② `GRANT USAGE ON SCHEMA public TO role`
- ③ 表权限 7 种：`SELECT` `INSERT` `UPDATE` `DELETE` `TRUNCATE` `REFERENCES` `TRIGGER`；序列：`USAGE` `SELECT` `UPDATE`；函数：`EXECUTE`
- ④ 行级安全策略 RLS（第 9 步）

两个内置概念先记住：

- **`PUBLIC`**：伪角色，代表「所有角色」。默认 `PUBLIC` 有所有库的 `CONNECT` 和 `public` schema 的 `USAGE`。**PG 15 起 `public` schema 默认不再给 `PUBLIC` 建表权限**——所以普通角色 `CREATE TABLE` 会看到 `permission denied for schema public`（不是 bug，是安全加固）。
- **所有者（owner）**：谁建的表谁就是 owner。owner 固有 `DROP` / `ALTER` / `GRANT` 权力，**REVOKE 收不走**；但普通权限（`SELECT` 等）可以 REVOKE（包括 owner 自己）。

`\dp 表名` 的输出读法：

```
 Schema |  Name  | Type  |     Access privileges     | Column privileges | Policies
--------+--------+-------+---------------------------+-------------------+----------
 public | orders | table | postgres=arwdDxt/postgres+|                   |
        |        |       | app_rw=arwd/postgres     +|                   |
        |        |       | readonly=r/postgres       |                   |
```

`被授权者=权限字母/授权者`。字母含义：`a`=INSERT `r`=SELECT `w`=UPDATE `d`=DELETE `D`=TRUNCATE `x`=REFERENCES `t`=TRIGGER。

---

## 4. 演练：给 shop 配四个角色

全程用 `./setup/pg-docker.sh psql`（超级用户）和 `./setup/pg-docker.sh psql <role>`（各角色）交替执行。

### 4.1 建角色

```sql
-- 超级用户执行
CREATE ROLE readonly NOLOGIN;                    -- 权限组：不能登录，只用来打包权限
CREATE ROLE app_rw LOGIN PASSWORD 'app_rw';      -- 业务后端账号
CREATE ROLE app_ro LOGIN PASSWORD 'app_ro';      -- 报表 / 只读账号
GRANT readonly TO app_ro;                        -- 角色成员关系：app_ro 继承 readonly 的权限
\du
```

```
 Role name |                         Attributes                         | Member of
-----------+------------------------------------------------------------+------------
 app_ro    |                                                            | {readonly}
 app_rw    |                                                            | {}
 readonly  | Cannot login                                               | {}
```

> 角色（ROLE）既是「用户」（`LOGIN`）也是「权限组」（`NOLOGIN`）。权限给组、账号加入组，比逐个账号授权好维护。

### 4.2 没授权时：什么都不能碰

```sql
-- 以 app_rw 执行
SELECT COUNT(*) FROM products;
-- ERROR:  permission denied for table products
SELECT has_table_privilege('products', 'SELECT');      -- f
```

### 4.3 授权：库 → schema → 表

```sql
-- 超级用户执行
GRANT CONNECT ON DATABASE shop TO app_rw, app_ro;
GRANT USAGE ON SCHEMA public TO app_rw, app_ro;
GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA public TO app_rw;
GRANT SELECT ON ALL TABLES IN SCHEMA public TO readonly;
\dp orders
```

> 前两句其实是显式确认默认就有的权限（`PUBLIC` 默认有 `CONNECT`/`USAGE`）。**如果哪天 `REVOKE CONNECT ... FROM PUBLIC` 收紧过，就必须显式授**，所以好习惯是写全三层。

验证：

```sql
-- app_rw：能读能写
SELECT COUNT(*) FROM products;                                  -- 24
INSERT INTO categories (name) VALUES ('测试') RETURNING id;     -- 7

-- app_ro（只继承 readonly 的 SELECT）：能读不能写
SELECT COUNT(*) FROM products;                                  -- 24
INSERT INTO categories (name) VALUES ('x');
-- ERROR:  permission denied for table categories
```

**序列权限的小知识**：shop 的表用 `GENERATED ALWAYS AS IDENTITY`，**IDENTITY 列的序列不需要额外授权**。如果表用的是老式 `SERIAL`（底层是普通序列 + `nextval` 默认值），插入会报：

```
ERROR:  permission denied for sequence categories_id_seq
```

解决办法：`GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA public TO app_rw;`。

### 4.4 表权限 ≠ 一切：app_rw 仍然做不了的事

| app_rw 尝试 | 结果 |
|---|---|
| `DROP TABLE reviews;` | `ERROR: must be owner of table reviews` |
| `ALTER TABLE products ADD COLUMN x int;` | `ERROR: must be owner of table products` |
| `CREATE TABLE evil(i int);` | `ERROR: permission denied for schema public` |
| `COPY (SELECT 1) TO PROGRAM 'id';` | `ERROR: must be superuser or have privileges of the pg_execute_server_program role to COPY to or from an external program` |
| `CREATE ROLE evil2 LOGIN;` | `ERROR: permission denied to create role` |
| `SELECT rolpassword FROM pg_authid;` | `ERROR: permission denied for table pg_authid` |

看最后两行：这就是「应用账号不是超级用户」的意义——注入进来也拿不到密码哈希，也执行不了系统命令。

### 4.5 REVOKE：收掉不该有的权限

「业务只做软删除」不是靠自觉，是收掉 `DELETE`：

```sql
-- 超级用户执行
REVOKE DELETE ON orders FROM app_rw;

-- app_rw 执行
DELETE FROM orders WHERE id = 1;
-- ERROR:  permission denied for table orders      ← 连一行都删不动（权限检查在执行前）
UPDATE products SET stock = stock WHERE id = 1;   -- 仍然可以
```

`orders` 上现在的权限是 `INSERT,SELECT,UPDATE`——正好对应 11 课的软删除设计。

### 4.6 列级授权：报表账号不许看 email

```sql
-- 超级用户执行
REVOKE SELECT ON users FROM readonly;
GRANT SELECT (id, username, created_at) ON users TO readonly;

-- app_ro 执行
SELECT id, username FROM users LIMIT 2;       -- 1|alice  2|bob    OK
SELECT email FROM users LIMIT 1;               -- ERROR: permission denied for table users
SELECT * FROM users LIMIT 1;                   -- ERROR: permission denied for table users（* 包含 email）
SELECT has_column_privilege('users', 'username', 'SELECT'),   -- t
       has_column_privilege('users', 'email', 'SELECT');      -- f
```

注意 `has_table_privilege('app_ro', 'users', 'SELECT')` 此时返回 `f`——列级授权不算表级授权。

### 4.7 新表陷阱：`GRANT ... ALL TABLES` 只管「当时已存在」的表

```sql
-- 超级用户执行
CREATE TABLE coupons (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    code TEXT NOT NULL UNIQUE,
    amount_cents INT NOT NULL
);
```

```sql
-- app_rw 执行
SELECT COUNT(*) FROM coupons;
-- ERROR:  permission denied for table coupons     ← 4.3 的 ALL TABLES 没覆盖到它
```

两种修法：

```sql
-- ① 补一句（针对已有表）
GRANT SELECT, INSERT, UPDATE, DELETE ON coupons TO app_rw;

-- ② 设置「以后新建的表」的默认权限（治本）
ALTER DEFAULT PRIVILEGES IN SCHEMA public
    GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO app_rw;

CREATE TABLE coupons2 (id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY, code TEXT NOT NULL UNIQUE);
-- 现在 app_rw 直接就能 SELECT coupons2
```

> ⚠️ **`ALTER DEFAULT PRIVILEGES` 的 `FOR ROLE` 细节**（真实踩坑点）：不带 `FOR ROLE` 时，默认权限记在**当前执行角色**名下，只对它以后建的表生效。
> 如果迁移（建表）由 `shop_owner` 跑，而你在超级用户会话里执行了不带 `FOR ROLE` 的语句，新表照样没权限。正确写法：
> ```sql
> ALTER DEFAULT PRIVILEGES FOR ROLE shop_owner IN SCHEMA public
>     GRANT SELECT ON TABLES TO readonly;
> ```
> 用 `\ddp` 查看当前默认权限记在谁名下。

### 4.8 查权限

```sql
-- 某角色都有哪些表权限
SELECT grantee, table_name, string_agg(privilege_type, ',' ORDER BY privilege_type) AS privs
FROM information_schema.role_table_grants
WHERE grantee IN ('app_rw', 'app_ro')
GROUP BY grantee, table_name ORDER BY 1, 2;

-- 函数式判断（自动考虑继承）
SELECT has_table_privilege('app_rw', 'orders', 'DELETE'),       -- f（4.5 收掉了）
       has_table_privilege('app_ro', 'products', 'SELECT');     -- t（继承自 readonly）

\dp orders          -- psql 内：看表 ACL
\ddp                -- psql 内：看默认权限
```

### 4.9 行级安全（RLS）：同一张表，不同人看不同行

列级授权管「哪些列」，RLS 管「哪些行」——多租户后端必备：

```sql
-- 超级用户执行
ALTER TABLE orders ENABLE ROW LEVEL SECURITY;
CREATE POLICY own_orders ON orders TO app_rw
    USING (user_id = current_setting('app.user_id', true)::bigint);
```

```sql
-- app_rw：不带身份 → 一行都看不到（RLS 打开后默认拒绝）
SELECT COUNT(*) FROM orders;                      -- 0

-- 带上身份 → 只能看到自己的订单
SET app.user_id = '1';
SELECT COUNT(*) FROM orders;                      -- 3（alice 的订单）

-- 伪造别人的订单 → 被策略拦住
INSERT INTO orders (user_id, status) VALUES (999, 'pending');
-- ERROR:  new row violates row-level security policy for table "orders"

-- app_ro 没给它任何策略 → 也是 0 行
-- 超级用户 / 表 owner 默认绕过 RLS → 20 行
```

> 应用里每个请求用 `SET LOCAL`（事务级，事务结束自动失效），不要用会话级 `SET` 污染连接池里的连接。Rust 写法见第 7 节。
> 想让**表 owner 也受 RLS 约束**：`ALTER TABLE orders FORCE ROW LEVEL SECURITY;`。

### 4.10 所有者模型：迁移账号和运行账号分开

生产上推荐三个角色：

| 角色 | 用途 | 权限 |
|---|---|---|
| `shop_owner`（NOLOGIN 或仅运维持有） | 跑迁移（DDL） | 表的 owner |
| `app_rw` | 应用运行时 | 表级 SELECT/INSERT/UPDATE/DELETE |
| `app_ro` | 报表/分析 | 表级 SELECT（敏感列除外） |

```sql
-- 超级用户执行
CREATE ROLE shop_owner NOLOGIN;
GRANT shop_owner TO postgres;
GRANT CREATE ON SCHEMA public TO shop_owner;        -- PG15+ 需要（public 不再给 PUBLIC 建表权）

SET ROLE shop_owner;                                 -- 以 owner 身份建表 → 这张表归 shop_owner
CREATE TABLE tags (id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY, name TEXT NOT NULL);
RESET ROLE;

SELECT tableowner FROM pg_tables WHERE tablename = 'tags';   -- shop_owner
```

现在 `app_rw` 想 `ALTER` / `DROP` 这张表 → `must be owner of table tags`。
而 `shop_owner` 自己即使被 `REVOKE ALL ON tags`，仍然能 `ALTER` / `DROP` / `GRANT`（固有权利）——所以「别把 owner 给应用账号」比「给 owner 少授权」靠谱。

> 删角色前要清依赖，否则：`ERROR: role "shop_owner" cannot be dropped because some objects depend on it`。处理：`REASSIGN OWNED BY shop_owner TO ...` / `DROP OWNED BY shop_owner` 后再 `DROP ROLE`。

---

## 5. 报错速查表

| 报错（原样） | 缺什么 | 怎么修 |
|---|---|---|
| `FATAL: role "x" does not exist` | 账号不存在 | `CREATE ROLE x LOGIN PASSWORD '...'`（或连错主机/端口） |
| `FATAL: password authentication failed for user "x"` | 密码错 | `ALTER ROLE x PASSWORD '...'`；检查 `pg_hba.conf` |
| `FATAL: database "nope" does not exist` | 库名写错 | 确认 `-d` / 连接串 |
| `FATAL: permission denied for database "shop"` | 缺 `CONNECT` | `GRANT CONNECT ON DATABASE shop TO x` |
| `ERROR: permission denied for schema public` | ①缺 `USAGE` ②建表缺 `CREATE`（PG15+） | `GRANT USAGE ON SCHEMA public TO x`；建表交给 owner |
| `ERROR: permission denied for table products` | 表级权限 | `GRANT SELECT ... ON products TO x` |
| `ERROR: permission denied for sequence x_id_seq` | `SERIAL` 列的序列 | `GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA public TO x` |
| `ERROR: must be owner of table products` | `ALTER`/`DROP`/`TRUNCATE` 需要 owner | 用迁移角色跑 DDL，别扩大应用权限 |
| `ERROR: permission denied to create role` | 无 `CREATEROLE` | 不修——应用不该建角色 |
| `ERROR: must be superuser or have privileges of the pg_execute_server_program role` | `COPY ... TO PROGRAM` | 不修——应用更不该有 |
| `ERROR: new row violates row-level security policy for table "orders"` | RLS 策略不通过 | 检查事务里设的身份 `set_config` |

---

## 6. MySQL 对照

```sql
-- MySQL 8：必须先建用户，GRANT 不再隐式建用户
-- （否则 ERROR 1410: You are not allowed to create a user with GRANT）
CREATE USER 'app'@'%' IDENTIFIED BY 'app_pw';
GRANT SELECT, INSERT, UPDATE, DELETE ON shop.* TO 'app'@'%';
REVOKE DELETE ON shop.* FROM 'app'@'%';
SHOW GRANTS FOR 'app'@'%';
FLUSH PRIVILEGES;     -- 只有直接改 mysql.user 表才需要；GRANT/REVOKE 之后不需要
```

```
-- SHOW GRANTS FOR 'app'@'%' 输出
GRANT USAGE ON *.* TO `app`@`%`
GRANT SELECT, INSERT, UPDATE ON `shop`.* TO `app`@`%`
```

以 `app` 执行被收权的语句：`ERROR 1142 (42000): DELETE command denied to user 'app'@'localhost' for table 'users'`。

| | PostgreSQL | MySQL |
|---|---|---|
| 账号粒度 | `role` | `'user'@'host'`（host 也是身份的一部分） |
| 库级权限 | `CONNECT` / `USAGE`（schema 层） | `ON shop.*`（库名+表名一层） |
| 列级授权 | `GRANT SELECT (col) ON t` | `GRANT SELECT (col) ON db.t` |
| 查权限 | `\dp` / `information_schema.role_table_grants` | `SHOW GRANTS FOR ...` |
| 行级 | RLS（内置，策略 + `USING`） | 无内置 RLS，靠视图/应用层 |

---

## 7. Rust / sqlx 视角

### 7.1 两个账号、两个连接串

```bash
# .env（运行时：最小权限）
DATABASE_URL=postgres://app_rw:app_rw@localhost:5432/shop
# 迁移专用（部署步骤里用，不进应用进程）
MIGRATE_URL=postgres://shop_owner:...@localhost:5432/shop
```

```bash
# 部署时先用 owner 跑迁移，再用 app_rw 启动服务
sqlx migrate run --database-url "$MIGRATE_URL"
```

本教程的 `rust-shop-api` / `rust-sqlx-demo` 是 `sqlx::migrate!("./migrations").run(&pool).await?`——**迁移和业务共用一个 pool**。SQLite 和小项目没问题；上了最小权限之后，运行账号 `app_rw` 跑迁移会看到 `permission denied for schema public` / `must be owner of table ...`。两种选择：

- 小项目：应用账号就是 owner（简单，但 `DROP`/`ALTER` 权限也给了它）；
- 生产：迁移与运行分离（上表的两个账号）。

### 7.2 `query!` 宏编译期校验与权限

`sqlx::query!` 在**编译期**用 `DATABASE_URL` 连库校验 SQL（21 课）——用的是编译机上环境变量里的账号。如果编译机用 owner 账号，而线上用 `app_rw`，**编译通过 ≠ 运行时权限够**。想提前发现，就在测试/CI 里用运行时账号跑一遍（`cargo sqlx prepare` 或集成测试连 `app_rw`）：连不通、查不了，编译/测试就挂——「跑得通 = 权限刚好够」。

### 7.3 权限错误怎么映射

```rust
// PostgreSQL: SQLSTATE 42501 = insufficient_privilege
// （permission denied for table / must be owner / must be superuser 都是它）
match err {
    sqlx::Error::Database(db) if db.code().as_deref() == Some("42501") => {
        tracing::error!(%db, "数据库权限不足，检查 GRANT（23 课）");
        AppError::Internal   // 500，同时告警——这是部署配置问题，不是用户问题
    }
    _ => AppError::from(err),
}
```

### 7.4 RLS 身份：每个事务里 `set_config(..., true)`

```rust
let mut tx = pool.begin().await?;
// 第三个参数 true = 事务级（等价 SET LOCAL），事务结束自动失效，不污染连接池
sqlx::query("SELECT set_config('app.user_id', $1, true)")
    .bind(user_id.to_string())
    .execute(&mut *tx)
    .await?;
let (cnt,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM orders")
    .fetch_one(&mut *tx)
    .await?;      // 只数得到 user_id 自己的订单
tx.commit().await?;
```

### 7.5 SQLite 只读池

见第 2 节：`SqliteConnectOptions::read_only(true)`，写入返回 `sqlx::Error::Database`（`code() == Some("8")`）。适合报表接口、健康检查、只读副本任务。

---

## 8. 常见坑

| 坑 | 说明 |
|---|---|
| 应用账号 = 超级用户 / owner | 注入即全库失守；`DROP`/`ALTER`/`COPY TO PROGRAM` 全在它手里 |
| 只授表权限，忘了 schema `USAGE` | 三层缺一层就是 `permission denied`；`CONNECT`/`USAGE` 显式写全 |
| `GRANT ... ON ALL TABLES` 以为一劳永逸 | 只覆盖当时已有的表；新表靠 `ALTER DEFAULT PRIVILEGES` |
| `ALTER DEFAULT PRIVILEGES` 没写 `FOR ROLE` | 记在当前角色名下；迁移角色建的表不受益，`\ddp` 核对 |
| `SERIAL` 序列没授权 | 报 `permission denied for sequence ...`；`IDENTITY` 列不需要 |
| 以为 `REVOKE` 能限制 owner | owner 固有 `DROP`/`ALTER`/`GRANT`；限制 owner 用 `FORCE ROW LEVEL SECURITY` 或换 owner |
| 用 `PUBLIC` 图省事 | `GRANT ... TO PUBLIC` 给所有角色（含未来的），等于没管 |
| RLS 打开后忘了设身份 | 所有查询返回 0 行（默认拒绝）；`current_setting(..., true)` 返回 NULL 也不匹配任何行 |
| 直接 `DROP ROLE` | 有依赖报错；先 `REASSIGN OWNED` / `DROP OWNED BY` |
| `FLUSH PRIVILEGES` 当咒语 | MySQL 里 `GRANT`/`REVOKE` 是立即生效的，只有改表才需要它 |

---

## 练习

1. 新建角色 `app_report`（LOGIN），要求：能 `SELECT` shop 所有表，但 `users` 表只能看 `id, username, created_at`。写出完整授权 SQL。
2. `app_rw` 要能更新 `orders` 的 `status`，但不能改 `user_id` / `total_cents`。写出授权语句（提示：列级 `UPDATE`）。
3. 迁移角色 `shop_owner` 以后建的新表，`app_rw` 要自动有增删改查权限。写出 `ALTER DEFAULT PRIVILEGES` 语句（注意 `FOR ROLE`）。
4. 为什么 `REVOKE SELECT ON users FROM app_ro` 之后再 `GRANT SELECT (id, username) ON users TO app_ro` 时，应该授给 `app_ro` 还是 `readonly`？说明理由。
5. 写一个查询列出 `app_rw` 在 `orders` 上拥有的全部表级权限，并单独判断它有没有 `DELETE`。
6. 用 RLS 让 `app_rw` 只能看自己的 `reviews`（`reviews.user_id = current_setting('app.user_id')`），写出 DDL；并说明为什么不能只用 `SET app.user_id = '1'`（会话级）在连接池里。

<details><summary>答案</summary>

```sql
-- 1.
CREATE ROLE app_report LOGIN PASSWORD 'app_report';
GRANT CONNECT ON DATABASE shop TO app_report;
GRANT USAGE ON SCHEMA public TO app_report;
GRANT SELECT ON ALL TABLES IN SCHEMA public TO app_report;
REVOKE SELECT ON users FROM app_report;                      -- 先收表级
GRANT SELECT (id, username, created_at) ON users TO app_report;

-- 2.
GRANT UPDATE (status) ON orders TO app_rw;
-- 验证：UPDATE orders SET status='paid' WHERE id=1;  OK
--       UPDATE orders SET user_id=999 WHERE id=1;   ERROR: permission denied for table orders

-- 3.
ALTER DEFAULT PRIVILEGES FOR ROLE shop_owner IN SCHEMA public
    GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO app_rw;
-- 不带 FOR ROLE 时只对「当前执行者」以后建的表生效，迁移用 shop_owner 跑就白授了

-- 4.
-- 授给 app_ro（或授权组 readonly）。列级授权是「授给谁、谁有这一列」：
-- 授给 app_ro → 只有 app_ro 能看；授给 readonly → 组里所有成员都继承到这一列权限。
-- 报表组通常希望授权集中管理 → 授给 readonly 更一致；若只有这一个账号，授给 app_ro 也行。

-- 5.
SELECT privilege_type
FROM information_schema.role_table_grants
WHERE grantee = 'app_rw' AND table_name = 'orders'
ORDER BY 1;
-- 或
SELECT has_table_privilege('app_rw', 'orders', 'DELETE');

-- 6.
ALTER TABLE reviews ENABLE ROW LEVEL SECURITY;
CREATE POLICY own_reviews ON reviews TO app_rw
    USING (user_id = current_setting('app.user_id', true)::bigint);
-- 事务级：BEGIN; SELECT set_config('app.user_id', '1', true); ... COMMIT;
-- 连接池里每条连接会被复用：会话级 SET 会残留到下一个请求（看到别人的数据，或该看的看不到）。
-- 必须用事务级（SET LOCAL / set_config(..., true)）。
```
</details>

---

← 上一课：[22 · Diesel 深度剖析](22-Diesel深度剖析.md) | 下一课：[24 · 备份与恢复](24-备份与恢复.md) · [返回目录](../README.md)
