use std::time::Instant;
use sqlx::sqlite::SqlitePool;
use sqlx::Column;
use sqlx::Row;
use anyhow::Result;

use crate::models::{FreeQueryResponse, QueryResult, SubmitResponse, ValidationType};

pub async fn execute_query(pool: &SqlitePool, sql: &str) -> Result<QueryResult> {
    let start = Instant::now();

    let trimmed = sql.trim();
    // 按第一个关键字判断是"查询"（返回行数据）还是"执行"（返回受影响行数）
    let head = trimmed.to_uppercase();
    let is_query = ["SELECT", "WITH", "VALUES", "EXPLAIN", "PRAGMA"]
        .iter()
        .any(|kw| head.starts_with(kw));

    if is_query {
        let rows = sqlx::query(trimmed).fetch_all(pool).await?;

        let columns: Vec<String> = if rows.is_empty() {
            vec![]
        } else {
            rows[0]
                .columns()
                .iter()
                .map(|c| c.name().to_string())
                .collect()
        };

        let mut data: Vec<Vec<serde_json::Value>> = Vec::new();
        for row in &rows {
            let mut row_data = Vec::with_capacity(columns.len());
            for i in 0..columns.len() {
                row_data.push(cell_to_json(row, i));
            }
            data.push(row_data);
        }

        let elapsed = start.elapsed().as_millis() as u64;

        Ok(QueryResult {
            columns,
            rows: data,
            row_count: rows.len(),
            execution_time_ms: elapsed,
        })
    } else {
        let result = sqlx::query(trimmed).execute(pool).await?;
        let rows_affected = result.rows_affected();
        let elapsed = start.elapsed().as_millis() as u64;

        Ok(QueryResult {
            columns: vec!["rows_affected".into()],
            rows: vec![vec![
                serde_json::Value::Number((rows_affected as i64).into()),
            ]],
            row_count: 1,
            execution_time_ms: elapsed,
        })
    }
}

pub async fn validate_exercise(
    pool: &SqlitePool,
    student_sql: &str,
    expected_sql: &str,
    validation: &ValidationType,
) -> SubmitResponse {
    let student_result = execute_query(pool, student_sql).await;
    let expected_result = execute_query(pool, expected_sql).await;

    match (student_result, expected_result) {
        (Ok(sr), Ok(er)) => {
            let passed = match validation {
                ValidationType::ExactMatch => compare_exact(&sr, &er),
                ValidationType::RowCount => sr.row_count == er.row_count,
                ValidationType::Contains => compare_contains(&sr, &er),
            };

            let message = if passed {
                "✅ 恭喜，回答正确！".into()
            } else {
                match validation {
                    ValidationType::ExactMatch => "❌ 结果不完全匹配，请检查你的 SQL 语句。".into(),
                    ValidationType::RowCount => format!(
                        "❌ 行数不匹配（你的结果：{} 行，预期：{} 行）",
                        sr.row_count, er.row_count
                    ),
                    ValidationType::Contains => "❌ 你的结果未包含所有预期的行，请检查 WHERE 条件和 JOIN 关系。".into(),
                }
            };

            SubmitResponse {
                passed,
                message,
                student_result: Some(sr),
                expected_result: if passed { None } else { Some(er) },
                hint: None,
            }
        }
        (Err(e), _) => SubmitResponse {
            passed: false,
            message: format!("❌ SQL 执行错误：{}", e),
            student_result: None,
            expected_result: None,
            hint: Some("检查 SQL 语法是否正确，表名和列名是否拼写正确。".into()),
        },
        (Ok(sr), Err(_)) => SubmitResponse {
            passed: false,
            message: "❌ 验证过程出错，请联系管理员。".into(),
            student_result: Some(sr),
            expected_result: None,
            hint: None,
        },
    }
}

pub async fn free_query(pool: &SqlitePool, sql: &str) -> FreeQueryResponse {
    match execute_query(pool, sql).await {
        Ok(result) => FreeQueryResponse {
            success: true,
            result: Some(result),
            error: None,
        },
        Err(e) => FreeQueryResponse {
            success: false,
            result: None,
            error: Some(format!("{}", e)),
        },
    }
}

fn compare_exact(a: &QueryResult, b: &QueryResult) -> bool {
    if a.columns != b.columns || a.row_count != b.row_count {
        return false;
    }
    a.rows == b.rows
}

/// 把一个单元格按 **SQLite 运行时类型** 转成 JSON：
/// INTEGER → 整数、REAL → 浮点、TEXT → 字符串、BLOB → `0x` 十六进制、NULL → null。
///
/// 注意 sqlx 并没有为 `serde_json::Value` 实现 `Decode`（即便开启 `json` feature 也只有 `Json<T>`），
/// 直接 `try_get::<serde_json::Value>` 会永远失败并得到 null，所以这里按类型依次尝试解码。
/// SQLite 是动态类型系统，列声明类型不等于实际存储类型，因此按值而不是按列判断。
fn cell_to_json(row: &sqlx::sqlite::SqliteRow, index: usize) -> serde_json::Value {
    use serde_json::Value;

    if let Ok(v) = row.try_get::<Option<i64>, _>(index) {
        return v.map(Value::from).unwrap_or(Value::Null);
    }
    if let Ok(v) = row.try_get::<Option<f64>, _>(index) {
        return v
            .map(|f| Value::Number(serde_json::Number::from_f64(f).unwrap_or_else(|| 0.into())))
            .unwrap_or(Value::Null);
    }
    if let Ok(v) = row.try_get::<Option<String>, _>(index) {
        return v.map(Value::String).unwrap_or(Value::Null);
    }
    if let Ok(Some(bytes)) = row.try_get::<Option<Vec<u8>>, _>(index) {
        let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        return Value::String(format!("0x{hex}"));
    }
    Value::Null
}

fn compare_contains(student: &QueryResult, expected: &QueryResult) -> bool {
    let expected_set: std::collections::HashSet<_> =
        expected.rows.iter().collect();
    let student_set: std::collections::HashSet<_> =
        student.rows.iter().collect();
    expected_set.is_subset(&student_set)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[tokio::test]
    async fn cells_are_decoded_by_runtime_type() {
        let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
        let rows = sqlx::query("SELECT 1 AS i, 1.5 AS f, 'text' AS t, NULL AS n, x'4142' AS b")
            .fetch_all(&pool)
            .await
            .unwrap();
        let row = &rows[0];
        assert_eq!(cell_to_json(row, 0), json!(1));
        assert_eq!(cell_to_json(row, 1), json!(1.5));
        assert_eq!(cell_to_json(row, 2), json!("text"));
        assert_eq!(cell_to_json(row, 3), json!(null));
        assert_eq!(cell_to_json(row, 4), json!("0x4142"));
    }

    #[tokio::test]
    async fn execute_query_returns_real_values_not_nulls() {
        let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::query("CREATE TABLE t (id INTEGER PRIMARY KEY, name TEXT, price REAL)")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO t (name, price) VALUES ('a', 9.5)")
            .execute(&pool)
            .await
            .unwrap();

        let result = execute_query(&pool, "SELECT id, name, price FROM t")
            .await
            .unwrap();
        assert_eq!(result.columns, vec!["id", "name", "price"]);
        assert_eq!(result.rows, vec![vec![json!(1), json!("a"), json!(9.5)]])
    }
}
