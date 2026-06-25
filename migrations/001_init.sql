CREATE TABLE categories (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    description TEXT
);

CREATE TABLE products (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    category_id INTEGER REFERENCES categories(id),
    price REAL NOT NULL,
    stock INTEGER NOT NULL DEFAULT 0,
    created_at TEXT DEFAULT (datetime('now'))
);

CREATE TABLE customers (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    email TEXT UNIQUE NOT NULL,
    city TEXT,
    created_at TEXT DEFAULT (datetime('now'))
);

CREATE TABLE orders (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    customer_id INTEGER REFERENCES customers(id),
    order_date TEXT DEFAULT (datetime('now')),
    status TEXT NOT NULL DEFAULT 'pending'
);

CREATE TABLE order_items (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    order_id INTEGER REFERENCES orders(id),
    product_id INTEGER REFERENCES products(id),
    quantity INTEGER NOT NULL,
    unit_price REAL NOT NULL
);

-- =========== 类别 ===========
INSERT INTO categories (id, name, description) VALUES
(1, '电子产品', '手机、电脑、平板等电子设备'),
(2, '图书', '各类书籍和电子书'),
(3, '服装', '男装、女装、童装'),
(4, '食品', '零食、饮料、生鲜'),
(5, '运动户外', '运动器材、户外装备');

-- =========== 商品 ===========
INSERT INTO products (id, name, category_id, price, stock) VALUES
(1, 'iPhone 15', 1, 6999.00, 50),
(2, 'MacBook Pro', 1, 14999.00, 30),
(3, 'AirPods Pro', 1, 1899.00, 100),
(4, 'iPad Air', 1, 4799.00, 40),
(5, '深入理解计算机系统', 2, 89.00, 200),
(6, '数据库系统概念', 2, 79.00, 150),
(7, '算法导论', 2, 99.00, 120),
(8, 'Go语言程序设计', 2, 59.00, 180),
(9, '运动T恤', 3, 129.00, 300),
(10, '牛仔裤', 3, 259.00, 250),
(11, '冲锋衣', 3, 599.00, 80),
(12, '运动鞋', 3, 459.00, 150),
(13, '坚果礼盒', 4, 89.00, 500),
(14, '有机牛奶', 4, 12.50, 600),
(15, '进口巧克力', 4, 45.00, 350),
(16, '瑜伽垫', 5, 69.00, 200),
(17, '跑步机', 5, 2999.00, 15),
(18, '篮球', 5, 129.00, 100),
(19, '露营帐篷', 5, 899.00, 25),
(20, '哑铃套装', 5, 359.00, 60);

-- =========== 客户 ===========
INSERT INTO customers (id, name, email, city) VALUES
(1, '张三', 'zhangsan@example.com', '北京'),
(2, '李四', 'lisi@example.com', '上海'),
(3, '王五', 'wangwu@example.com', '广州'),
(4, '赵六', 'zhaoliu@example.com', '深圳'),
(5, '孙七', 'sunqi@example.com', '北京'),
(6, '周八', 'zhouba@example.com', '上海'),
(7, '吴九', 'wujiu@example.com', '杭州'),
(8, '郑十', 'zhengshi@example.com', '成都');

-- =========== 订单 ===========
INSERT INTO orders (id, customer_id, order_date, status) VALUES
(1, 1, '2025-01-15 10:30:00', 'completed'),
(2, 1, '2025-02-20 14:00:00', 'completed'),
(3, 2, '2025-03-05 09:15:00', 'completed'),
(4, 2, '2025-03-10 16:45:00', 'shipped'),
(5, 3, '2025-04-01 11:00:00', 'completed'),
(6, 4, '2025-04-15 08:30:00', 'pending'),
(7, 5, '2025-05-01 13:20:00', 'completed'),
(8, 5, '2025-05-10 10:00:00', 'completed'),
(9, 6, '2025-05-20 15:30:00', 'shipped'),
(10, 7, '2025-06-01 09:00:00', 'pending'),
(11, 8, '2025-06-10 12:00:00', 'completed'),
(12, 3, '2025-06-15 17:00:00', 'pending');

-- =========== 订单明细 ===========
INSERT INTO order_items (order_id, product_id, quantity, unit_price) VALUES
(1, 1, 1, 6999.00),
(1, 3, 1, 1899.00),
(2, 5, 2, 89.00),
(3, 2, 1, 14999.00),
(3, 4, 1, 4799.00),
(3, 3, 1, 1899.00),
(4, 9, 3, 129.00),
(4, 10, 2, 259.00),
(5, 7, 1, 99.00),
(5, 8, 1, 59.00),
(6, 17, 1, 2999.00),
(7, 1, 1, 6999.00),
(7, 12, 2, 459.00),
(8, 13, 3, 89.00),
(8, 14, 10, 12.50),
(9, 15, 5, 45.00),
(9, 16, 1, 69.00),
(10, 11, 1, 599.00),
(10, 18, 2, 129.00),
(11, 19, 1, 899.00),
(11, 20, 1, 359.00),
(12, 6, 1, 79.00),
(12, 5, 1, 89.00);
