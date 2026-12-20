// feat: 实现 AI 课表图片识别
//! AI 图片识别：调用 OpenAI 兼容多模态接口，把课表图片识别为结构化课程数据。
//!
//! 仅当用户主动触发时发送图片；识别结果需人工预览确认后再导入。

use base64::Engine;
use serde::{Deserialize, Serialize};

use super::model::{AiConfig, Course};

/// 识别结果：老师 + 学期 + 课程列表 + AI 原始文本（用于预览）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecognitionResult {
    pub teacher: String,
    pub term_name: String,
    pub courses: Vec<Course>,
    /// AI 返回的原始文本，便于用户在预览时核对。
    pub raw: String,
}

/// 识别错误。
#[derive(Debug, thiserror::Error)]
pub enum AiError {
    #[error("接口地址为空，请先配置 AI 接口")]
    MissingConfig,
    #[error("网络请求失败：{0}")]
    Request(#[from] reqwest::Error),
    #[error("接口返回非 200：状态码 {0}")]
    BadStatus(u16),
    #[error("解析识别结果失败：{0}")]
    Parse(String),
}

pub type Result<T> = std::result::Result<T, AiError>;

/// 构建 OpenAI 兼容的 chat/completions 完整地址。
fn chat_url(base: &str) -> String {
    let b = base.trim_end_matches('/');
    if b.ends_with("/chat/completions") {
        b.to_string()
    } else {
        format!("{}/chat/completions", b)
    }
}

/// 识别课表图片。
///
/// `image_bytes` 为图片原始字节；`mime` 为图片 MIME 类型（如 image/png）。
pub async fn recognize(
    config: &AiConfig,
    image_bytes: &[u8],
    mime: &str,
) -> Result<RecognitionResult> {
    if config.base_url.trim().is_empty() || config.api_key.trim().is_empty() {
        return Err(AiError::MissingConfig);
    }

    let b64 = base64::engine::general_purpose::STANDARD.encode(image_bytes);
    let data_url = format!("data:{};base64,{}", mime, b64);

    let prompt = build_prompt();
    let body = serde_json::json!({
        "model": config.model,
        "messages": [
            {
                "role": "user",
                "content": [
                    { "type": "text", "text": prompt },
                    { "type": "image_url", "image_url": { "url": data_url } }
                ]
            }
        ]
    });

    let client = reqwest::Client::new();
    let resp = client
        .post(chat_url(&config.base_url))
        .bearer_auth(&config.api_key)
        .json(&body)
        .send()
        .await?;

    let status = resp.status();
    if !status.is_success() {
        return Err(AiError::BadStatus(status.as_u16()));
    }

    let text = resp.text().await?;
    parse_response(&text)
}

/// 从接口返回文本中提取 AI 输出的内容字段。
fn parse_response(text: &str) -> Result<RecognitionResult> {
    let root: serde_json::Value =
        serde_json::from_str(text).map_err(|e| AiError::Parse(e.to_string()))?;

    // OpenAI 兼容格式：choices[0].message.content
    let content = root
        .get("choices")
        .and_then(|c| c.get(0))
        .and_then(|c| c.get("message"))
        .and_then(|m| m.get("content"))
        .and_then(|c| c.as_str())
        .ok_or_else(|| AiError::Parse("响应中缺少 choices[0].message.content".into()))?;

    parse_content(content)
}

/// 从 AI 输出的文本中解析结构化课表（容错：优先提取 JSON，失败则回退纯文本）。
fn parse_content(content: &str) -> Result<RecognitionResult> {
    // 尝试提取 JSON 代码块或裸 JSON
    let json_text = extract_json(content);
    if let Some(jt) = json_text {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&jt) {
            if let Some(r) = build_from_json(&v, content) {
                return Ok(r);
            }
        }
    }

    // 回退：返回空课程 + 原始文本，由前端预览后人工补全
    Ok(RecognitionResult {
        teacher: String::new(),
        term_name: String::new(),
        courses: vec![],
        raw: content.to_string(),
    })
}

/// 从文本中提取 JSON（支持 ```json ... ``` 代码块或裸对象）。
fn extract_json(text: &str) -> Option<String> {
    // 优先匹配代码块
    if let Some(start) = text.find("```") {
        let rest = &text[start + 3..];
        if let Some(end) = rest.find("```") {
            let inner = &rest[..end];
            let inner = inner.trim_start_matches("json").trim_start_matches("JSON").trim();
            return Some(inner.to_string());
        }
    }
    // 匹配第一个 { 到最后一个 }
    let s = text.find('{')?;
    let e = text.rfind('}')?;
    if e > s {
        Some(text[s..=e].to_string())
    } else {
        None
    }
}

/// 从 JSON 值构建识别结果；结构不符返回 None。
fn build_from_json(v: &serde_json::Value, raw: &str) -> Option<RecognitionResult> {
    let teacher = v.get("teacher").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let term_name = v
        .get("term")
        .or_else(|| v.get("term_name"))
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();

    let courses = v.get("courses")?.as_array()?;
    let mut parsed = Vec::new();
    for item in courses {
        let weekday = item.get("weekday").and_then(|x| x.as_u64())? as u8;
        // period 已由提示词约定为 0-based（0=第一节），直接信任；仅做边界校验
        let period = item.get("period").and_then(|x| x.as_u64())? as usize;
        let class = item.get("class").and_then(|x| x.as_str()).unwrap_or("").to_string();
        let subject = item.get("subject").and_then(|x| x.as_str()).unwrap_or("").to_string();
        if weekday == 0 || weekday > 5 || period > 5 || class.is_empty() || subject.is_empty() {
            continue; // 跳过非法条目
        }
        parsed.push(Course { weekday, period, class, subject });
    }
    Some(RecognitionResult {
        teacher,
        term_name,
        courses: parsed,
        raw: raw.to_string(),
    })
}

/// 构造给多模态模型的提示词。
fn build_prompt() -> String {
    r#"你是一名教务助理。请识别这张教师课表图片，并严格按以下 JSON 结构输出（不要输出任何其他文字、解释或 Markdown）：

{
  "teacher": "老师姓名",
  "term": "学期名称",
  "courses": [
    {"weekday": 1, "period": 0, "class": "班级名", "subject": "科目"}
  ]
}

规则：
1. weekday 用 1~5 表示周一至周五。
2. period 用 0 表示第一节、1 表示第二节，以此类推（从 0 开始）。
3. class 保留课表中的班级写法（如"一年级1班"）。
4. 只输出上课的节次，忽略课间休息、午休等非上课时段。
5. 若同一节课在多个班级，请拆成多条 courses 记录。"#
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chat_url_normalizes() {
        assert_eq!(chat_url("https://x.com/v1"), "https://x.com/v1/chat/completions");
        assert_eq!(chat_url("https://x.com/v1/"), "https://x.com/v1/chat/completions");
        assert_eq!(
            chat_url("https://x.com/v1/chat/completions"),
            "https://x.com/v1/chat/completions"
        );
    }

    #[test]
    fn extract_json_from_code_block() {
        let s = "好的，识别如下：\n```json\n{\"teacher\":\"陈老师\",\"courses\":[]}\n```";
        let j = extract_json(s).unwrap();
        assert!(j.contains("陈老师"));
    }

    #[test]
    fn extract_json_bare() {
        let s = "结果 {\"teacher\":\"李老师\",\"courses\":[]} 完毕";
        let j = extract_json(s).unwrap();
        assert!(j.starts_with('{') && j.ends_with('}'));
    }

    #[test]
    fn build_from_json_parses_courses() {
        let v = serde_json::json!({
            "teacher": "陈老师",
            "term": "2026—2027 第一学期",
            "courses": [
                {"weekday": 1, "period": 0, "class": "一年级2班", "subject": "英语"},
                {"weekday": 1, "period": 1, "class": "一年级3班", "subject": "英语"}
            ]
        });
        let r = build_from_json(&v, "raw").unwrap();
        assert_eq!(r.teacher, "陈老师");
        assert_eq!(r.courses.len(), 2);
        assert_eq!(r.courses[0].period, 0);
        assert_eq!(r.courses[1].period, 1);
    }

    #[test]
    fn invalid_entries_are_skipped() {
        // weekday=0 或 period>5 的非法条目应被跳过
        let v = serde_json::json!({
            "teacher": "王老师",
            "courses": [
                {"weekday": 0, "period": 0, "class": "一4班", "subject": "语文"},
                {"weekday": 1, "period": 9, "class": "一4班", "subject": "语文"},
                {"weekday": 1, "period": 0, "class": "一4班", "subject": "语文"}
            ]
        });
        let r = build_from_json(&v, "raw").unwrap();
        assert_eq!(r.courses.len(), 1, "仅保留合法条目");
        assert_eq!(r.courses[0].period, 0);
    }
}
