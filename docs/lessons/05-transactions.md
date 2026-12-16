# 事务：保证数据一致性的基石

> **概念**：事务

## 事务的核心：ACID

- **原子性 (Atomicity)**：要么全做，要么全不做
- **一致性 (Consistency)**：事务前后数据满足所有约束
- **隔离性 (Isolation)**：并发事务之间不互相干扰
- **持久性 (Durability)**：提交后数据不会丢失

SQLite 的事务在 WAL 模式下是**读写并行、写写串行**：任意时刻只有一个写事务能提交，读事务可以并发进行。这比多数数据库的默认隔离级别更严格，代价是写并发能力有限——对单机 Web 服务来说通常完全够用。

## sqlx 中的事务：begin / commit / rollback

```rust
use sqlx::SqlitePool;

// 手动事务：精确控制每一步
async fn transfer(pool: &SqlitePool, from: i64, to: i64, amount: f64) -> anyhow::Result<()> {
    // 1. 从池中借出一个连接并执行 BEGIN（SQLite 默认是 DEFERRED 事务）
    let mut tx = pool.begin().await?;

    // 2. 扣款：用 rows_affected 判断余额是否足够
    let affected = sqlx::query(
        "UPDATE accounts SET balance = balance - ? WHERE id = ? AND balance >= ?"
    )
    .bind(amount).bind(from).bind(amount)
    .execute(&mut *tx)          // 注意：解引用为 &mut SqliteConnection
    .await?;

    if affected.rows_affected() == 0 {
        tx.rollback().await?;   // 余额不足，回滚
        anyhow::bail!("insufficient balance");
    }

    // 3. 入账
    sqlx::query("UPDATE accounts SET balance = balance + ? WHERE id = ?")
        .bind(amount).bind(to)
        .execute(&mut *tx)
        .await?;

    // 4. 全部成功，提交
    tx.commit().await?;
    Ok(())
}
```

几个关键点：

- `Transaction` 持有从池里借出的连接；`commit()` / `rollback()` 之后连接自动归还池中。
- **忘记 commit 不会泄漏连接**：`Transaction` 实现了 `Drop`，未提交就被 drop 时自动 rollback。所以用 `?` 提前返回是安全的，只是要清楚数据没有保存。
- `&mut *tx` 把 `&mut Transaction` 解引用成 `&mut SqliteConnection`，sqlx 为两者都实现了 `Executor`。
- **事务内的所有语句必须走同一个 `tx`**。一旦用 `&pool` 执行某条语句，它就落在另一个连接上，脱离了事务。

### 选择事务模式

SQLite 有三种 `BEGIN` 模式，sqlx 通过 `begin_with` 传入事务开头的 SQL 语句来选择：

```rust
pool.begin().await?;                        // BEGIN           —— DEFERRED：第一次读/写时才加锁
pool.begin_with("BEGIN IMMEDIATE").await?;  // BEGIN IMMEDIATE —— 立刻拿写锁，拿不到就等待 busy_timeout 后报错
pool.begin_with("BEGIN EXCLUSIVE").await?;  // BEGIN EXCLUSIVE —— 独占锁（最严格）
```

高频并发写下推荐 `BEGIN IMMEDIATE`：它把"先读后写"的竞态从难以处理的 `SQLITE_BUSY` 死锁变成可重试的超时。本项目在 `src/config.rs` 中设置了 `busy_timeout(5s)`，让拿不到锁的连接先等待而不是立刻失败。

## 封装事务 helper

`src/repo.rs` 里有一个 `run_in_transaction`：开事务、调用闭包、根据返回值 commit 或 rollback。它的闭包参数类型是 `AsyncFnOnce`（Rust 1.85 起稳定），调用时要传 **async closure**（`async |tx| { ... }`），在 2021 edition 下同样可用。它目前只是示范代码，项目里还没有调用它；实际业务里直接写 begin / commit 三段式也很清晰。

## 常见陷阱

1. **事务太大** — 长事务会阻塞其他写连接，尽量拆分；绝不要在事务里做网络请求
2. **依赖自动 rollback 而不留痕** — drop 时自动 rollback 能保数据一致，但丢失的修改不会有任何日志；关键路径请显式 `rollback()` 并记录原因
3. **误用池连接** — 事务中途用 `&pool` 执行语句，看似成功却不在事务里
4. **先读后写的并发竞态** — 两个连接都读到旧值再各自写，必须用 `BEGIN IMMEDIATE` 或乐观锁（版本号）避免

## 📝 本课练习

### 练习 1：事务模拟：库存扣减

在「自由探索」中用**一条多语句**完成一次事务：给 product id=4 扣 3 件库存、id=3 扣 1 件，整段用 `BEGIN; ... COMMIT;` 包裹。然后在**这里**提交一条验证查询，查看两个商品当前的库存（2 行）。

> 💡 **提示**：先在自由探索执行：
> BEGIN; UPDATE products SET stock = stock - 3 WHERE id = 4; UPDATE products SET stock = stock - 1 WHERE id = 3; COMMIT;
> 返回的 rows_affected 是各语句计数的累加，BEGIN / COMMIT 会沿用上一条语句的计数，数值偏大属正常。
> 本题只需提交：SELECT id, stock FROM products WHERE id IN (3, 4) ORDER BY id
> 平台按第一条语句的关键字判断类型，以 BEGIN 开头会被当作"执行语句"而不是查询。

<!--
validation: RowCount
expected_sql: SELECT id, stock FROM products WHERE id IN (3, 4) ORDER BY id
-->

### 练习 2：缺少约束的后果

`products.stock` 只有 `NOT NULL`，**没有** `CHECK` 约束，所以写入负数会成功——这正说明"事务只保证原子性，不会替你定义业务规则"。先在「自由探索」中执行 `UPDATE products SET stock = -99 WHERE id = 20`，观察它竟然成功了；再执行 `UPDATE products SET stock = 60 WHERE id = 20` 恢复。最后在这里提交查询：找出所有库存为负的商品（正确恢复后应为 0 行）。

> 💡 **提示**：UPDATE ... SET stock = -99 ...;  -- 不会报错
> UPDATE ... SET stock = 60 ...;    -- 恢复
> 本题提交：SELECT id, stock FROM products WHERE stock < 0

<!--
validation: RowCount
expected_sql: SELECT id, stock FROM products WHERE stock < 0
-->

### 练习 3：找出订单总金额最高的客户

对已完成的订单，按客户汇总消费金额，降序排列。生产环境中这类"读出来再写回去"的统计通常需要在事务中读取以保证一致性。

> 💡 **提示**：JOIN orders + order_items, WHERE status='completed', GROUP BY customer

<!--
validation: Contains
expected_sql: SELECT c.name, SUM(oi.quantity * oi.unit_price) as total FROM customers c JOIN orders o ON c.id = o.customer_id JOIN order_items oi ON o.id = oi.order_id WHERE o.status = 'completed' GROUP BY c.id ORDER BY total DESC
-->
