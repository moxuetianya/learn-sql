use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize)]
pub struct LessonSummary {
    pub id: usize,
    pub title: String,
    pub concept: String,
    pub exercise_count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Lesson {
    pub id: usize,
    pub title: String,
    pub concept: String,
    pub content: String,
    pub exercises: Vec<Exercise>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Exercise {
    pub id: usize,
    pub title: String,
    pub instruction: String,
    pub hint: String,
    /// 参考答案：只在服务端判题时使用，不随 `/api/lessons/{id}` 下发（避免在页面源码 / 网络面板里剧透）。
    #[serde(skip_serializing)]
    pub expected_sql: String,
    pub validation: ValidationType,
}

#[derive(Debug, Clone, Serialize)]
pub enum ValidationType {
    ExactMatch,
    RowCount,
    Contains,
}

#[derive(Debug, Deserialize)]
pub struct SubmitRequest {
    pub sql: String,
}

#[derive(Debug, Serialize)]
pub struct SubmitResponse {
    pub passed: bool,
    pub message: String,
    pub student_result: Option<QueryResult>,
    pub expected_result: Option<QueryResult>,
    pub hint: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct QueryResult {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<serde_json::Value>>,
    pub row_count: usize,
    pub execution_time_ms: u64,
}

#[derive(Debug, Deserialize)]
pub struct FreeQueryRequest {
    pub sql: String,
}

#[derive(Debug, Serialize)]
pub struct FreeQueryResponse {
    pub success: bool,
    pub result: Option<QueryResult>,
    pub error: Option<String>,
}
