use std::time::Instant;
use sqlx::sqlite::SqlitePool;
use sqlx::Column;
use sqlx::Row;
use anyhow::Result;

use crate::models::{FreeQueryResponse, QueryResult, SubmitResponse, ValidationType};

pub async fn execute_query(pool: &SqlitePool, sql: &str) -> Result<QueryResult> {
    let start = Instant::now();

    let trimmed = sql.trim();
    let is_query = trimmed.to_uppercase().starts_with("SELECT")
        || trimmed.to_uppercase().starts_with("EXPLAIN")
        || trimmed.to_uppercase().starts_with("PRAGMA");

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
            let mut row_data = Vec::new();
            for (i, _) in columns.iter().enumerate() {
                let val: serde_json::Value = row
                    .try_get::<serde_json::Value, _>(i)
                    .unwrap_or(serde_json::Value::Null);
                row_data.push(val);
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

fn compare_contains(student: &QueryResult, expected: &QueryResult) -> bool {
    let expected_set: std::collections::HashSet<_> =
        expected.rows.iter().collect();
    let student_set: std::collections::HashSet<_> =
        student.rows.iter().collect();
    expected_set.is_subset(&student_set)
}
