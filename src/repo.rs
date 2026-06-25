use sqlx::{FromRow, SqlitePool, Sqlite};
use serde::Serialize;
use std::sync::Arc;

#[derive(Debug, FromRow, Serialize)]
pub struct Product {
    pub id: i64,
    pub name: String,
    pub category_id: i64,
    pub price: f64,
    pub stock: i64,
    pub created_at: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ProductWithCategory {
    pub id: i64,
    pub name: String,
    pub category_name: String,
    pub price: f64,
    pub stock: i64,
}

#[derive(Debug, FromRow, Serialize)]
pub struct CustomerOrderStats {
    pub name: String,
    pub order_count: i64,
    pub total_spent: f64,
}

#[async_trait::async_trait]
pub trait ProductRepo: Send + Sync {
    async fn list_paginated(
        &self,
        page: u32,
        per_page: u32,
    ) -> Result<(Vec<Product>, i64), sqlx::Error>;

    async fn find_by_id(&self, id: i64) -> Result<Option<Product>, sqlx::Error>;

    async fn search(
        &self,
        keyword: &str,
        min_price: Option<f64>,
        max_price: Option<f64>,
    ) -> Result<Vec<Product>, sqlx::Error>;

    async fn create(
        &self,
        name: &str,
        category_id: i64,
        price: f64,
        stock: i64,
    ) -> Result<i64, sqlx::Error>;

    async fn update_price(&self, id: i64, new_price: f64) -> Result<bool, sqlx::Error>;

    async fn stats_by_category(&self) -> Result<Vec<CategoryStats>, sqlx::Error>;
}

#[derive(Debug, FromRow, Serialize)]
pub struct CategoryStats {
    pub category_id: i64,
    pub category_name: String,
    pub product_count: i64,
    pub avg_price: f64,
    pub total_stock: i64,
}

pub struct ProductRepoImpl {
    pool: Arc<SqlitePool>,
}

impl ProductRepoImpl {
    pub fn new(pool: Arc<SqlitePool>) -> Self {
        Self { pool }
    }
}

#[async_trait::async_trait]
impl ProductRepo for ProductRepoImpl {
    async fn list_paginated(
        &self,
        page: u32,
        per_page: u32,
    ) -> Result<(Vec<Product>, i64), sqlx::Error> {
        let offset = ((page - 1) * per_page) as i64;
        let limit = per_page as i64;

        let total: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM products")
            .fetch_one(&*self.pool)
            .await?;

        let products: Vec<Product> = sqlx::query_as(
            "SELECT * FROM products ORDER BY id LIMIT ? OFFSET ?",
        )
        .bind(limit)
        .bind(offset)
        .fetch_all(&*self.pool)
        .await?;

        Ok((products, total.0))
    }

    async fn find_by_id(&self, id: i64) -> Result<Option<Product>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM products WHERE id = ?")
            .bind(id)
            .fetch_optional(&*self.pool)
            .await
    }

    async fn search(
        &self,
        keyword: &str,
        min_price: Option<f64>,
        max_price: Option<f64>,
    ) -> Result<Vec<Product>, sqlx::Error> {
        let keyword_param = format!("%{}%", keyword);

        let min = min_price.unwrap_or(0.0);
        let max = max_price.unwrap_or(f64::MAX);

        sqlx::query_as(
            "SELECT * FROM products
             WHERE name LIKE ? AND price >= ? AND price <= ?
             ORDER BY price",
        )
        .bind(&keyword_param)
        .bind(min)
        .bind(max)
        .fetch_all(&*self.pool)
        .await
    }

    async fn create(
        &self,
        name: &str,
        category_id: i64,
        price: f64,
        stock: i64,
    ) -> Result<i64, sqlx::Error> {
        let result = sqlx::query(
            "INSERT INTO products (name, category_id, price, stock) VALUES (?, ?, ?, ?)",
        )
        .bind(name)
        .bind(category_id)
        .bind(price)
        .bind(stock)
        .execute(&*self.pool)
        .await?;

        Ok(result.last_insert_rowid())
    }

    async fn update_price(&self, id: i64, new_price: f64) -> Result<bool, sqlx::Error> {
        let result = sqlx::query("UPDATE products SET price = ? WHERE id = ?")
            .bind(new_price)
            .bind(id)
            .execute(&*self.pool)
            .await?;

        Ok(result.rows_affected() > 0)
    }

    async fn stats_by_category(&self) -> Result<Vec<CategoryStats>, sqlx::Error> {
        sqlx::query_as(
            "SELECT
                c.id AS category_id,
                c.name AS category_name,
                COUNT(p.id) AS product_count,
                ROUND(AVG(p.price), 2) AS avg_price,
                SUM(p.stock) AS total_stock
             FROM categories c
             LEFT JOIN products p ON c.id = p.category_id
             GROUP BY c.id
             ORDER BY c.id",
        )
        .fetch_all(&*self.pool)
        .await
    }
}

#[async_trait::async_trait]
pub trait CustomerRepo: Send + Sync {
    async fn top_spenders(&self, limit: i64) -> Result<Vec<CustomerOrderStats>, sqlx::Error>;
}

pub struct CustomerRepoImpl {
    pool: Arc<SqlitePool>,
}

impl CustomerRepoImpl {
    pub fn new(pool: Arc<SqlitePool>) -> Self {
        Self { pool }
    }
}

#[async_trait::async_trait]
impl CustomerRepo for CustomerRepoImpl {
    async fn top_spenders(&self, limit: i64) -> Result<Vec<CustomerOrderStats>, sqlx::Error> {
        sqlx::query_as(
            "SELECT
                c.name,
                COUNT(DISTINCT o.id) AS order_count,
                COALESCE(SUM(oi.quantity * oi.unit_price), 0) AS total_spent
             FROM customers c
             LEFT JOIN orders o ON c.id = o.customer_id
             LEFT JOIN order_items oi ON o.id = oi.order_id
             WHERE o.status = 'completed' OR o.id IS NULL
             GROUP BY c.id, c.name
             ORDER BY total_spent DESC
             LIMIT ?",
        )
        .bind(limit)
        .fetch_all(&*self.pool)
        .await
    }
}

pub async fn run_in_transaction<F, T>(
    pool: &SqlitePool,
    f: F,
) -> Result<T, sqlx::Error>
where
    F: for<'c> AsyncFnOnce(&'c mut sqlx::Transaction<'_, Sqlite>) -> Result<T, sqlx::Error>,
{
    let mut tx = pool.begin().await?;
    match f(&mut tx).await {
        Ok(result) => {
            tx.commit().await?;
            Ok(result)
        }
        Err(e) => {
            tx.rollback().await?;
            Err(e)
        }
    }
}
