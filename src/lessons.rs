//! 课程数据：以 `docs/lessons/*.md` 为唯一来源。
//!
//! 每个课程文档的格式约定如下（解析规则见 [`parse_lesson`]）：
//!
//! ```text
//! # 课程标题
//!
//! > **概念**：概念名
//!
//! 正文（任意 Markdown）……
//!
//! ## 📝 本课练习
//!
//! ### 练习 1：习题标题
//!
//! 题目描述……
//!
//! > 💡 **提示**：提示文字（可多行，续行以 `> ` 开头）
//!
//! <!--
//! validation: RowCount | ExactMatch | Contains
//! expected_sql: 参考答案（单行）
//! -->
//! ```
//!
//! - 正文部分由 `/api/lessons/{id}` 原样返回给前端渲染；
//! - 练习部分解析为 [`Exercise`]，用于判题；
//! - 参考答案放在 HTML 注释里：GitHub 渲染时默认不可见，避免剧透，
//!   在编辑器中打开或查看 Raw 即可看到。
//!
//! 新增课程只需复制一份文档并在 [`LESSON_SOURCES`] 末尾追加一行，
//! `cargo test` 会校验所有文档能被正确解析。

use std::sync::OnceLock;

use crate::models::{Exercise, Lesson, LessonSummary, ValidationType};

/// 课程文档清单：(文件路径, 文件内容)。课程 id 即列表顺序（从 1 开始）。
const LESSON_SOURCES: &[(&str, &str)] = &[
    (
        "docs/lessons/01-connection-pool.md",
        include_str!("../docs/lessons/01-connection-pool.md"),
    ),
    (
        "docs/lessons/02-repository-pattern.md",
        include_str!("../docs/lessons/02-repository-pattern.md"),
    ),
    (
        "docs/lessons/03-migrations.md",
        include_str!("../docs/lessons/03-migrations.md"),
    ),
    (
        "docs/lessons/04-type-safety.md",
        include_str!("../docs/lessons/04-type-safety.md"),
    ),
    (
        "docs/lessons/05-transactions.md",
        include_str!("../docs/lessons/05-transactions.md"),
    ),
    (
        "docs/lessons/06-error-handling.md",
        include_str!("../docs/lessons/06-error-handling.md"),
    ),
    (
        "docs/lessons/07-testing.md",
        include_str!("../docs/lessons/07-testing.md"),
    ),
    (
        "docs/lessons/08-query-optimization.md",
        include_str!("../docs/lessons/08-query-optimization.md"),
    ),
    (
        "docs/lessons/09-schema-evolution.md",
        include_str!("../docs/lessons/09-schema-evolution.md"),
    ),
    (
        "docs/lessons/10-observability.md",
        include_str!("../docs/lessons/10-observability.md"),
    ),
];

/// 正文与练习部分的分隔标题（整行精确匹配）。
const EXERCISES_HEADING: &str = "## 📝 本课练习";
/// 概念行前缀，后接全角或半角冒号。
const CONCEPT_PREFIX: &str = "> **概念**";
/// 提示行前缀，后接全角或半角冒号。
const HINT_PREFIX: &str = "> 💡 **提示**";
/// 答案块（HTML 注释）起止标记。
const ANSWER_OPEN: &str = "<!--";
const ANSWER_CLOSE: &str = "-->";

/// 所有课程。文档在编译期嵌入、启动后首次访问时解析一次并缓存。
pub fn all_lessons() -> &'static [Lesson] {
    static LESSONS: OnceLock<Vec<Lesson>> = OnceLock::new();
    LESSONS.get_or_init(|| {
        LESSON_SOURCES
            .iter()
            .enumerate()
            .map(|(idx, (path, source))| {
                parse_lesson(idx + 1, source)
                    .unwrap_or_else(|err| panic!("课程文档 `{path}` 解析失败：{err}"))
            })
            .collect()
    })
}

pub fn lesson_summaries() -> Vec<LessonSummary> {
    all_lessons()
        .iter()
        .map(|l| LessonSummary {
            id: l.id,
            title: l.title.clone(),
            concept: l.concept.clone(),
            exercise_count: l.exercises.len(),
        })
        .collect()
}

pub fn get_lesson(id: usize) -> Option<Lesson> {
    all_lessons().iter().find(|l| l.id == id).cloned()
}

pub fn get_exercise(lesson_id: usize, exercise_id: usize) -> Option<Exercise> {
    all_lessons()
        .iter()
        .find(|l| l.id == lesson_id)?
        .exercises
        .iter()
        .find(|e| e.id == exercise_id)
        .cloned()
}

type ParseResult<T> = Result<T, String>;

/// 把一篇课程文档解析为 [`Lesson`]。错误信息带行号，便于直接定位问题。
pub fn parse_lesson(id: usize, source: &str) -> ParseResult<Lesson> {
    let lines: Vec<&str> = source.lines().collect();
    let mut cursor = 0;

    // 1. 第一行必须是 `# 课程标题`
    skip_blank(&lines, &mut cursor);
    let title = lines
        .get(cursor)
        .and_then(|line| line.strip_prefix("# "))
        .ok_or("第 1 个非空行必须是 `# 课程标题`")?
        .trim()
        .to_string();
    cursor += 1;

    // 2. 紧接着是 `> **概念**：xxx`
    skip_blank(&lines, &mut cursor);
    let concept_line = cursor;
    let concept = lines
        .get(cursor)
        .and_then(|line| strip_prefixed_colon(line, CONCEPT_PREFIX))
        .ok_or_else(|| format!("第 {} 行必须是 `> **概念**：xxx`", concept_line + 1))?
        .trim()
        .to_string();
    cursor += 1;

    // 3. 正文：概念行之后到练习标题之前
    let body_start = cursor.min(lines.len());
    let exercises_start = lines[body_start..]
        .iter()
        .position(|line| line.trim() == EXERCISES_HEADING)
        .map(|pos| pos + body_start);
    let content_end = exercises_start.unwrap_or(lines.len());
    let content = lines[body_start..content_end].join("\n").trim().to_string();

    // 4. 练习：每个 `### ` 开启一道题
    let mut exercises = Vec::new();
    if let Some(mut i) = exercises_start {
        i += 1;
        while i < lines.len() {
            if lines[i].starts_with("### ") {
                let (exercise, next) = parse_exercise(&lines, i)?;
                exercises.push(exercise);
                i = next;
            } else {
                i += 1;
            }
        }
    }

    Ok(Lesson {
        id,
        title,
        concept,
        content,
        exercises,
    })
}

/// 解析从 `start` 行开始的一道习题，返回习题与下一题起始行下标。
fn parse_exercise(lines: &[&str], start: usize) -> ParseResult<(Exercise, usize)> {
    let heading = lines[start].strip_prefix("### ").unwrap_or_default().trim();
    let (ex_id, title) = parse_exercise_heading(heading).ok_or_else(|| {
        format!(
            "第 {} 行：习题标题应为 `### 练习 N：标题`，实际为 `{}`",
            start + 1,
            heading
        )
    })?;

    let mut i = start + 1;
    let mut instruction_lines: Vec<&str> = Vec::new();
    let mut hint_lines: Vec<&str> = Vec::new();
    let mut validation: Option<ValidationType> = None;
    let mut expected_sql: Option<String> = None;

    while i < lines.len() {
        let line = lines[i];
        if line.starts_with("### ") || line.trim() == EXERCISES_HEADING {
            break;
        }

        if let Some(first) = strip_prefixed_colon(line, HINT_PREFIX) {
            hint_lines.push(first.trim());
            i += 1;
            // 提示可以多行，续行以 `> ` 开头
            while let Some(rest) = lines.get(i).and_then(|l| l.strip_prefix("> ")) {
                hint_lines.push(rest.trim());
                i += 1;
            }
            continue;
        }

        if line.trim() == ANSWER_OPEN {
            i += 1;
            let mut closed = false;
            while i < lines.len() {
                let inner = lines[i].trim();
                if inner == ANSWER_CLOSE {
                    closed = true;
                    i += 1;
                    break;
                }
                if let Some(value) = inner.strip_prefix("validation:") {
                    validation = Some(parse_validation(value.trim()).ok_or_else(|| {
                        format!(
                            "第 {} 行：validation 只能是 RowCount / ExactMatch / Contains，实际为 `{}`",
                            i + 1,
                            value.trim()
                        )
                    })?);
                } else if let Some(value) = inner.strip_prefix("expected_sql:") {
                    expected_sql = Some(value.trim().to_string());
                } else if !inner.is_empty() {
                    return Err(format!(
                        "第 {} 行：答案块中只能是 `validation:` 或 `expected_sql:`，实际为 `{}`",
                        i + 1,
                        inner
                    ));
                }
                i += 1;
            }
            if !closed {
                return Err(format!("第 {} 行：答案块缺少 `-->` 结束标记", start + 1));
            }
            continue;
        }

        // 题目描述：提示 / 答案之前的所有内容
        if hint_lines.is_empty() && validation.is_none() {
            instruction_lines.push(line);
        }
        i += 1;
    }

    let instruction = instruction_lines.join("\n").trim().to_string();
    if instruction.is_empty() {
        return Err(format!("第 {} 行：习题缺少题目描述", start + 1));
    }
    let validation =
        validation.ok_or_else(|| format!("第 {} 行：习题答案块缺少 `validation:`", start + 1))?;
    let expected_sql = expected_sql
        .filter(|sql| !sql.is_empty())
        .ok_or_else(|| format!("第 {} 行：习题答案块缺少 `expected_sql:`", start + 1))?;

    Ok((
        Exercise {
            id: ex_id,
            title,
            instruction,
            hint: hint_lines.join("\n").trim().to_string(),
            expected_sql,
            validation,
        },
        i,
    ))
}

/// 解析 `练习 1：标题` 形式的标题行，取其中的数字作为习题 id。
fn parse_exercise_heading(heading: &str) -> Option<(usize, String)> {
    let (number_part, title) = heading
        .split_once('：')
        .or_else(|| heading.split_once(':'))?;
    let digits: String = number_part.chars().filter(|c| c.is_ascii_digit()).collect();
    let id = digits.parse().ok()?;
    Some((id, title.trim().to_string()))
}

fn parse_validation(value: &str) -> Option<ValidationType> {
    match value {
        "RowCount" => Some(ValidationType::RowCount),
        "ExactMatch" => Some(ValidationType::ExactMatch),
        "Contains" => Some(ValidationType::Contains),
        _ => None,
    }
}

/// 去掉 `prefix` 以及紧随其后的全角/半角冒号。
fn strip_prefixed_colon<'a>(line: &'a str, prefix: &str) -> Option<&'a str> {
    let rest = line.strip_prefix(prefix)?;
    rest.strip_prefix('：').or_else(|| rest.strip_prefix(':'))
}

fn skip_blank(lines: &[&str], cursor: &mut usize) {
    while *cursor < lines.len() && lines[*cursor].trim().is_empty() {
        *cursor += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
# 示例课程

> **概念**：示例

## 第一节

正文内容。

## 📝 本课练习

### 练习 1：第一题

请查询 **所有** 商品。

> 💡 **提示**：第一行提示
> 第二行提示

<!--
validation: RowCount
expected_sql: SELECT * FROM products
-->

### 练习 2：第二题

请统计数量。

> 💡 **提示**: 半角冒号也可以

<!--
validation: Contains
expected_sql: SELECT COUNT(*) FROM products
-->
";

    #[test]
    fn parses_a_well_formed_document() {
        let lesson = parse_lesson(7, SAMPLE).expect("sample should parse");

        assert_eq!(lesson.id, 7);
        assert_eq!(lesson.title, "示例课程");
        assert_eq!(lesson.concept, "示例");
        assert_eq!(lesson.content, "## 第一节\n\n正文内容。");
        assert_eq!(lesson.exercises.len(), 2);

        let first = &lesson.exercises[0];
        assert_eq!(first.id, 1);
        assert_eq!(first.title, "第一题");
        assert_eq!(first.instruction, "请查询 **所有** 商品。");
        assert_eq!(first.hint, "第一行提示\n第二行提示");
        assert_eq!(first.expected_sql, "SELECT * FROM products");
        assert!(matches!(first.validation, ValidationType::RowCount));

        let second = &lesson.exercises[1];
        assert_eq!(second.id, 2);
        assert_eq!(second.hint, "半角冒号也可以");
        assert_eq!(second.expected_sql, "SELECT COUNT(*) FROM products");
        assert!(matches!(second.validation, ValidationType::Contains));
    }

    #[test]
    fn allows_a_document_without_exercises() {
        let lesson = parse_lesson(1, "# 只有正文\n\n> **概念**：无题\n\n正文\n").unwrap();
        assert!(lesson.exercises.is_empty());
        assert_eq!(lesson.content, "正文");
    }

    #[test]
    fn rejects_malformed_documents_with_line_numbers() {
        let no_title = "> **概念**：x\n\n正文";
        assert!(parse_lesson(1, no_title).unwrap_err().contains("课程标题"));

        let no_concept = "# 标题\n\n正文";
        assert!(parse_lesson(1, no_concept).unwrap_err().contains("第 3 行"));

        let bad_heading = "# 标题\n\n> **概念**：x\n\n## 📝 本课练习\n\n### 没有编号\n\n题\n\n<!--\nvalidation: RowCount\nexpected_sql: SELECT 1\n-->";
        assert!(parse_lesson(1, bad_heading)
            .unwrap_err()
            .contains("第 7 行"));

        let bad_validation = "# 标题\n\n> **概念**：x\n\n## 📝 本课练习\n\n### 练习 1：题\n\n题\n\n<!--\nvalidation: Maybe\nexpected_sql: SELECT 1\n-->";
        assert!(parse_lesson(1, bad_validation)
            .unwrap_err()
            .contains("Maybe"));

        let missing_answer = "# 标题\n\n> **概念**：x\n\n## 📝 本课练习\n\n### 练习 1：题\n\n题\n\n<!--\nvalidation: RowCount\n-->";
        assert!(parse_lesson(1, missing_answer)
            .unwrap_err()
            .contains("expected_sql"));
    }

    #[test]
    fn all_lesson_docs_are_well_formed() {
        let lessons = all_lessons();
        assert!(!lessons.is_empty(), "至少要有一篇课程文档");

        for (idx, lesson) in lessons.iter().enumerate() {
            assert_eq!(lesson.id, idx + 1, "课程 id 应与文件顺序一致");
            assert!(!lesson.title.is_empty(), "第 {} 课缺少标题", lesson.id);
            assert!(!lesson.concept.is_empty(), "第 {} 课缺少概念", lesson.id);
            assert!(!lesson.content.is_empty(), "第 {} 课缺少正文", lesson.id);
            assert!(
                !lesson.exercises.is_empty(),
                "第 {} 课至少应有 1 道习题，实际 {} 道",
                lesson.id,
                lesson.exercises.len()
            );

            for (jdx, exercise) in lesson.exercises.iter().enumerate() {
                assert_eq!(exercise.id, jdx + 1, "第 {} 课习题编号应连续", lesson.id);
                assert!(
                    !exercise.title.is_empty(),
                    "第 {} 课习题 {} 缺少标题",
                    lesson.id,
                    exercise.id
                );
                assert!(
                    !exercise.instruction.is_empty(),
                    "第 {} 课习题 {} 缺少描述",
                    lesson.id,
                    exercise.id
                );
                assert!(
                    !exercise.hint.is_empty(),
                    "第 {} 课习题 {} 缺少提示",
                    lesson.id,
                    exercise.id
                );
                assert!(
                    !exercise.expected_sql.is_empty(),
                    "第 {} 课习题 {} 缺少答案",
                    lesson.id,
                    exercise.id
                );
            }
        }
    }

    #[test]
    fn answers_never_leak_into_rendered_content() {
        for lesson in all_lessons() {
            for needle in [
                "expected_sql",
                ANSWER_OPEN,
                EXERCISES_HEADING,
                "> 💡 **提示**",
            ] {
                assert!(
                    !lesson.content.contains(needle),
                    "第 {} 课正文泄漏了 `{needle}`",
                    lesson.id
                );
            }
            for exercise in &lesson.exercises {
                assert!(
                    !exercise.instruction.contains("expected_sql"),
                    "第 {} 课习题 {} 的描述泄漏了答案",
                    lesson.id,
                    exercise.id
                );
            }
        }
    }

    #[test]
    fn lesson_json_does_not_expose_answer_field() {
        let expected_keys: std::collections::BTreeSet<&str> =
            ["id", "title", "instruction", "hint", "validation"]
                .into_iter()
                .collect();

        for lesson in all_lessons() {
            let json = serde_json::to_value(lesson).expect("lesson should serialize");
            let exercises = json["exercises"]
                .as_array()
                .expect("exercises should be an array");
            assert_eq!(exercises.len(), lesson.exercises.len());
            for ex in exercises {
                let keys: std::collections::BTreeSet<&str> = ex
                    .as_object()
                    .expect("exercise should be an object")
                    .keys()
                    .map(String::as_str)
                    .collect();
                assert_eq!(
                    keys, expected_keys,
                    "第 {} 课习题的接口字段应只有 {expected_keys:?}（不能下发 expected_sql）",
                    lesson.id
                );
            }
        }

        // 服务端判题仍然拿得到参考答案
        assert!(!get_exercise(1, 1)
            .expect("exercise 1-1")
            .expected_sql
            .is_empty());
    }

    #[test]
    fn lesson_ids_are_unique_and_summaries_match() {
        let lessons = all_lessons();
        let summaries = lesson_summaries();
        assert_eq!(lessons.len(), summaries.len());
        for (lesson, summary) in lessons.iter().zip(&summaries) {
            assert_eq!(lesson.id, summary.id);
            assert_eq!(lesson.title, summary.title);
            assert_eq!(lesson.exercises.len(), summary.exercise_count);
        }
        assert!(get_lesson(1).is_some());
        assert!(get_lesson(0).is_none());
        assert!(get_exercise(1, 3).is_some());
        assert!(get_exercise(1, 4).is_none());
    }
}
