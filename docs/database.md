# 示例数据库说明

学习平台自带一个精简的**电商数据库**，所有课程的 SQL 练习都基于它。数据库在服务首次启动时由 [`migrations/001_init.sql`](../migrations/001_init.sql) 自动创建（文件 `learn-sql.db`，已被 `.gitignore` 忽略），不需要手工导入。

## 表关系图

```mermaid
erDiagram
    categories ||--o{ products : "1 : N"
    customers ||--o{ orders : "1 : N"
    orders ||--o{ order_items : "1 : N"
    products ||--o{ order_items : "1 : N"

    categories {
        INTEGER id PK
        TEXT name
        TEXT description
    }
    products {
        INTEGER id PK
        TEXT name
        INTEGER category_id FK
        REAL price
        INTEGER stock
        TEXT created_at
    }
    customers {
        INTEGER id PK
        TEXT name
        TEXT email UK
        TEXT city
        TEXT created_at
    }
    orders {
        INTEGER id PK
        INTEGER customer_id FK
        TEXT order_date
        TEXT status
    }
    order_items {
        INTEGER id PK
        INTEGER order_id FK
        INTEGER product_id FK
        INTEGER quantity
        REAL unit_price
    }
```

- 一个**类别**有多个**商品**，一个商品只属于一个类别。
- 一个**客户**有多个**订单**；`order_items` 是订单与商品之间的多对多关联表，并记录下单时的单价 `unit_price`（可能与商品当前价格不同）。
- 除 `sqlite_sequence`（`AUTOINCREMENT` 自动维护）外，所有表都由迁移脚本创建，可随时在「自由探索」里执行 `SELECT sql FROM sqlite_master` 查看建表语句。

## categories — 商品类别（5 行）

| 列 | 类型 | 说明 |
|----|------|------|
| `id` | INTEGER PK | 自增主键 |
| `name` | TEXT NOT NULL | 类别名 |
| `description` | TEXT | 描述 |

| id | name | description |
|----|------|-------------|
| 1 | 电子产品 | 手机、电脑、平板等电子设备 |
| 2 | 图书 | 各类书籍和电子书 |
| 3 | 服装 | 男装、女装、童装 |
| 4 | 食品 | 零食、饮料、生鲜 |
| 5 | 运动户外 | 运动器材、户外装备 |

## products — 商品（20 行）

| 列 | 类型 | 说明 |
|----|------|------|
| `id` | INTEGER PK | 自增主键 |
| `name` | TEXT NOT NULL | 商品名 |
| `category_id` | INTEGER FK → categories | 所属类别 |
| `price` | REAL NOT NULL | 单价 |
| `stock` | INTEGER NOT NULL DEFAULT 0 | 库存（**没有** CHECK 约束，见第 5 课练习） |
| `created_at` | TEXT | 默认 `datetime('now')`，可空 |

| id | name | category_id | price | stock |
|----|------|-------------|-------|-------|
| 1 | iPhone 15 | 1 | 6999.00 | 50 |
| 2 | MacBook Pro | 1 | 14999.00 | 30 |
| 3 | AirPods Pro | 1 | 1899.00 | 100 |
| 4 | iPad Air | 1 | 4799.00 | 40 |
| 5 | 深入理解计算机系统 | 2 | 89.00 | 200 |
| 6 | 数据库系统概念 | 2 | 79.00 | 150 |
| 7 | 算法导论 | 2 | 99.00 | 120 |
| 8 | Go语言程序设计 | 2 | 59.00 | 180 |
| 9 | 运动T恤 | 3 | 129.00 | 300 |
| 10 | 牛仔裤 | 3 | 259.00 | 250 |
| 11 | 冲锋衣 | 3 | 599.00 | 80 |
| 12 | 运动鞋 | 3 | 459.00 | 150 |
| 13 | 坚果礼盒 | 4 | 89.00 | 500 |
| 14 | 有机牛奶 | 4 | 12.50 | 600 |
| 15 | 进口巧克力 | 4 | 45.00 | 350 |
| 16 | 瑜伽垫 | 5 | 69.00 | 200 |
| 17 | 跑步机 | 5 | 2999.00 | 15 |
| 18 | 篮球 | 5 | 129.00 | 100 |
| 19 | 露营帐篷 | 5 | 899.00 | 25 |
| 20 | 哑铃套装 | 5 | 359.00 | 60 |

## customers — 客户（8 行）

| 列 | 类型 | 说明 |
|----|------|------|
| `id` | INTEGER PK | 自增主键 |
| `name` | TEXT NOT NULL | 姓名 |
| `email` | TEXT NOT NULL **UNIQUE** | 邮箱（唯一约束，见第 6 课练习） |
| `city` | TEXT | 城市 |
| `created_at` | TEXT | 注册时间 |

| id | name | email | city |
|----|------|-------|------|
| 1 | 张三 | zhangsan@example.com | 北京 |
| 2 | 李四 | lisi@example.com | 上海 |
| 3 | 王五 | wangwu@example.com | 广州 |
| 4 | 赵六 | zhaoliu@example.com | 深圳 |
| 5 | 孙七 | sunqi@example.com | 北京 |
| 6 | 周八 | zhouba@example.com | 上海 |
| 7 | 吴九 | wujiu@example.com | 杭州 |
| 8 | 郑十 | zhengshi@example.com | 成都 |

## orders — 订单（12 行）

| 列 | 类型 | 说明 |
|----|------|------|
| `id` | INTEGER PK | 自增主键 |
| `customer_id` | INTEGER FK → customers | 下单客户 |
| `order_date` | TEXT | 下单时间，格式 `YYYY-MM-DD HH:MM:SS` |
| `status` | TEXT NOT NULL DEFAULT 'pending' | 订单状态 |

`status` 是用 TEXT 表示的枚举，没有 CHECK 约束，取值含义：

| 值 | 含义 | 数量 |
|----|------|------|
| `pending` | 待处理 | 3 |
| `shipped` | 已发货 | 2 |
| `completed` | 已完成 | 7 |

| id | customer_id | order_date | status |
|----|-------------|------------|--------|
| 1 | 1 | 2025-01-15 10:30:00 | completed |
| 2 | 1 | 2025-02-20 14:00:00 | completed |
| 3 | 2 | 2025-03-05 09:15:00 | completed |
| 4 | 2 | 2025-03-10 16:45:00 | shipped |
| 5 | 3 | 2025-04-01 11:00:00 | completed |
| 6 | 4 | 2025-04-15 08:30:00 | pending |
| 7 | 5 | 2025-05-01 13:20:00 | completed |
| 8 | 5 | 2025-05-10 10:00:00 | completed |
| 9 | 6 | 2025-05-20 15:30:00 | shipped |
| 10 | 7 | 2025-06-01 09:00:00 | pending |
| 11 | 8 | 2025-06-10 12:00:00 | completed |
| 12 | 3 | 2025-06-15 17:00:00 | pending |

## order_items — 订单明细（23 行）

| 列 | 类型 | 说明 |
|----|------|------|
| `id` | INTEGER PK | 自增主键 |
| `order_id` | INTEGER FK → orders | 所属订单 |
| `product_id` | INTEGER FK → products | 商品 |
| `quantity` | INTEGER NOT NULL | 数量 |
| `unit_price` | REAL NOT NULL | 下单时单价 |

| order_id | product_id | quantity | unit_price |
|----------|------------|----------|------------|
| 1 | 1 | 1 | 6999.00 |
| 1 | 3 | 1 | 1899.00 |
| 2 | 5 | 2 | 89.00 |
| 3 | 2 | 1 | 14999.00 |
| 3 | 4 | 1 | 4799.00 |
| 3 | 3 | 1 | 1899.00 |
| 4 | 9 | 3 | 129.00 |
| 4 | 10 | 2 | 259.00 |
| 5 | 7 | 1 | 99.00 |
| 5 | 8 | 1 | 59.00 |
| 6 | 17 | 1 | 2999.00 |
| 7 | 1 | 1 | 6999.00 |
| 7 | 12 | 2 | 459.00 |
| 8 | 13 | 3 | 89.00 |
| 8 | 14 | 10 | 12.50 |
| 9 | 15 | 5 | 45.00 |
| 9 | 16 | 1 | 69.00 |
| 10 | 11 | 1 | 599.00 |
| 10 | 18 | 2 | 129.00 |
| 11 | 19 | 1 | 899.00 |
| 11 | 20 | 1 | 359.00 |
| 12 | 6 | 1 | 79.00 |
| 12 | 5 | 1 | 89.00 |

> 示例数据是"满连接"的：每个客户都有订单、每个商品都被买过、每个类别都有商品。因此直接 `customers LEFT JOIN orders` 不会出现 `NULL` 行；想观察 `NULL`，可以把过滤条件写进 `ON` 子句（如第 4 课练习 2 的 `AND o.status = 'shipped'`），或者连接一个不存在的 id。

## 常用探索查询

```sql
-- 查看所有建表语句
SELECT name, sql FROM sqlite_master WHERE type = 'table' ORDER BY name;

-- 每个类别的商品数与均价
SELECT c.name, COUNT(p.id) AS n, ROUND(AVG(p.price), 2) AS avg_price
FROM categories c LEFT JOIN products p ON p.category_id = c.id
GROUP BY c.id ORDER BY c.id;

-- 每个客户的消费总额（仅已完成订单）
SELECT c.name, SUM(oi.quantity * oi.unit_price) AS total
FROM customers c
JOIN orders o ON o.customer_id = c.id AND o.status = 'completed'
JOIN order_items oi ON oi.order_id = o.id
GROUP BY c.id ORDER BY total DESC;

-- 按月销售额
SELECT strftime('%Y-%m', o.order_date) AS month, SUM(oi.quantity * oi.unit_price) AS revenue
FROM orders o JOIN order_items oi ON oi.order_id = o.id
GROUP BY month ORDER BY month;

-- 查看查询计划
EXPLAIN QUERY PLAN SELECT * FROM orders WHERE status = 'completed';
```

## 数据被练习改动了怎么办

部分练习会修改数据或结构（扣库存、建索引、加 `discount` 列、插入测试客户）。这些都是正常现象，但如果你希望回到初始状态：

```bash
rm -f learn-sql.db learn-sql.db-shm learn-sql.db-wal
cargo run
```

迁移器发现 `products` 表为空时会重新执行整个 `001_init.sql`。
