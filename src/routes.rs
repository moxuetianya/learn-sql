use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::Json,
    routing::{get, post},
    Router,
};
use serde::Serialize;
use sqlx::sqlite::SqlitePool;
use sqlx::Row;
use std::sync::Arc;

use crate::config::AppConfig;
use crate::eval;
use crate::lessons;
use crate::models::{
    FreeQueryRequest, Lesson, LessonSummary, SubmitRequest, SubmitResponse,
};

pub struct AppState {
    pub pool: SqlitePool,
    pub config: Arc<AppConfig>,
}

#[derive(Serialize)]
struct ApiError {
    error: String,
}

pub fn create_router(pool: SqlitePool, config: Arc<AppConfig>) -> Router {
    let state = Arc::new(AppState { pool, config });

    Router::new()
        .route("/api/lessons", get(list_lessons))
        .route("/api/lessons/{lesson_id}", get(get_lesson))
        .route(
            "/api/lessons/{lesson_id}/exercises/{exercise_id}/submit",
            post(submit_exercise),
        )
        .route("/api/query", post(free_query))
        .route("/api/config", get(get_config))
        .route("/api/health", get(health_check))
        .route("/api/migrations", get(list_migrations))
        .route("/api/stats", get(db_stats))
        .fallback_service(tower_http::services::ServeDir::new("static"))
        .with_state(state)
}

async fn list_lessons() -> Json<Vec<LessonSummary>> {
    Json(lessons::lesson_summaries())
}

async fn get_lesson(
    Path(lesson_id): Path<usize>,
) -> Result<Json<Lesson>, (StatusCode, Json<ApiError>)> {
    lessons::get_lesson(lesson_id).map(Json).ok_or_else(|| {
        (
            StatusCode::NOT_FOUND,
            Json(ApiError {
                error: "课程不存在".into(),
            }),
        )
    })
}

async fn submit_exercise(
    State(state): State<Arc<AppState>>,
    Path((lesson_id, exercise_id)): Path<(usize, usize)>,
    Json(req): Json<SubmitRequest>,
) -> Result<Json<SubmitResponse>, (StatusCode, Json<ApiError>)> {
    let exercise = lessons::get_exercise(lesson_id, exercise_id).ok_or_else(|| {
        (
            StatusCode::NOT_FOUND,
            Json(ApiError {
                error: "习题不存在".into(),
            }),
        )
    })?;

    let mut response = eval::validate_exercise(
        &state.pool,
        &req.sql,
        &exercise.expected_sql,
        &exercise.validation,
    )
    .await;

    if !response.passed {
        response.hint = Some(format!(
            "提示：{}\n\n期望 SQL：`{}`",
            exercise.hint, exercise.expected_sql
        ));
    }

    Ok(Json(response))
}

async fn free_query(
    State(state): State<Arc<AppState>>,
    Json(req): Json<FreeQueryRequest>,
) -> Json<crate::models::FreeQueryResponse> {
    Json(eval::free_query(&state.pool, &req.sql).await)
}

async fn get_config(State(state): State<Arc<AppState>>) -> Json<AppConfig> {
    Json((*state.config).clone())
}

async fn health_check(State(state): State<Arc<AppState>>) -> Json<serde_json::Value> {
    let db_ok = sqlx::query("SELECT 1").execute(&state.pool).await.is_ok();

    Json(serde_json::json!({
        "status": if db_ok { "healthy" } else { "unhealthy" },
        "database": if db_ok { "connected" } else { "disconnected" },
        "timestamp": chrono_now(),
    }))
}

async fn list_migrations(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Vec<serde_json::Value>>, (StatusCode, Json<ApiError>)> {
    let rows = sqlx::query("SELECT type, name, sql FROM sqlite_master WHERE sql IS NOT NULL ORDER BY name")
        .fetch_all(&state.pool)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ApiError { error: e.to_string() }),
            )
        })?;

    let migrations: Vec<_> = rows
        .iter()
        .map(|r| {
            serde_json::json!({
                "type": r.get::<String, _>(0),
                "name": r.get::<String, _>(1),
                "sql": r.get::<String, _>(2),
            })
        })
        .collect();

    Ok(Json(migrations))
}

async fn db_stats(
    State(state): State<Arc<AppState>>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    let pool = &state.pool;
    let pool_size = pool.size() as u32;
    let idle = pool.num_idle() as u32;
    let used = pool_size.saturating_sub(idle);

    let table_counts = sqlx::query(
        "SELECT 'products' as tbl, COUNT(*) as cnt FROM products
         UNION ALL SELECT 'customers', COUNT(*) FROM customers
         UNION ALL SELECT 'orders', COUNT(*) FROM orders
         UNION ALL SELECT 'order_items', COUNT(*) FROM order_items
         UNION ALL SELECT 'categories', COUNT(*) FROM categories",
    )
    .fetch_all(pool)
    .await
    .map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ApiError { error: e.to_string() }),
        )
    })?;

    let mut tables = serde_json::Map::new();
    for row in &table_counts {
        tables.insert(
            row.get::<String, _>(0),
            serde_json::Value::Number(row.get::<i64, _>(1).into()),
        );
    }

    Ok(Json(serde_json::json!({
        "connection_pool": {
            "size": pool_size,
            "idle": idle,
            "active": used,
        },
        "table_row_counts": tables,
    })))
}

fn chrono_now() -> String {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs().to_string())
        .unwrap_or_else(|_| "unknown".into())
}
