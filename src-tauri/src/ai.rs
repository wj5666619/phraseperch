//! R3 AI 助手：OpenAI 兼容 `/chat/completions` 接口。
//!
//! 首版能力：对单条文本剪贴板内容生成一句话摘要或候选标签。只读条目内容、
//! 不回写数据库；配置（地址 / 密钥 / 模型）存于本地设置，后续纳入落库加密。

use crate::db;
use crate::state::AppState;
use std::sync::Arc;
use std::time::Duration;
use tauri::State;

/// 请求内容截断上限，避免超长文本撑爆上下文与计费。
const CONTENT_LIMIT: usize = 2000;

#[derive(Debug, Clone, Copy)]
pub enum AiKind {
    /// 一句话摘要
    Summary,
    /// 候选标签（逗号分隔）
    Tags,
}

impl AiKind {
    fn from_str(kind: &str) -> Self {
        match kind {
            "tags" => AiKind::Tags,
            _ => AiKind::Summary,
        }
    }

    fn prompt(&self, content: &str) -> (String, String) {
        match self {
            AiKind::Summary => (
                "你是剪贴板摘要助手，输出简洁、客观。".to_string(),
                format!("用一句话概括以下剪贴板内容，不超过 60 字：\n{content}"),
            ),
            AiKind::Tags => (
                "你是剪贴板标签助手，只给标签，不解释。".to_string(),
                format!(
                    "为以下剪贴板内容提取 1–4 个简短中文标签，用逗号分隔，不要解释：\n{content}"
                ),
            ),
        }
    }
}

/// 解析当前生效的连接与思考参数：优先活动档案，缺省回退旧单组字段。
struct ResolvedProfile {
    base_url: String,
    api_key: String,
    model: String,
    enable_thinking: bool,
    reasoning_effort: String,
    thinking_budget: i64,
}

fn resolve_profile(settings: &crate::models::Settings) -> ResolvedProfile {
    let active = settings
        .ai_profiles
        .iter()
        .find(|p| p.id == settings.ai_active_profile)
        .cloned();
    match active {
        Some(p) => ResolvedProfile {
            base_url: p.base_url,
            api_key: p.api_key,
            model: p.model,
            enable_thinking: p.enable_thinking,
            reasoning_effort: p.reasoning_effort,
            thinking_budget: p.thinking_budget,
        },
        None => ResolvedProfile {
            base_url: settings.ai_base_url.clone(),
            api_key: settings.ai_api_key.clone(),
            model: settings.ai_model.clone(),
            enable_thinking: false,
            reasoning_effort: String::new(),
            thinking_budget: 0,
        },
    }
}

/// 调用 OpenAI 兼容接口，返回模型输出文本。
async fn chat(
    settings: &crate::models::Settings,
    kind: AiKind,
    content: &str,
) -> Result<String, String> {
    let profile = resolve_profile(settings);
    let base = profile.base_url.trim_end_matches('/');
    if base.is_empty() {
        return Err("未配置 AI 接口地址".to_string());
    }
    let model = if profile.model.trim().is_empty() {
        "gpt-4o-mini"
    } else {
        profile.model.trim()
    };

    let (system, user) = kind.prompt(content);
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?;

    // 组装请求体：思考参数按 OpenAI 兼容风格注入；其余协议后置。
    let mut body = serde_json::json!({
        "model": model,
        "messages": [
            { "role": "system", "content": system },
            { "role": "user", "content": user }
        ],
        "temperature": 0.3
    });
    if profile.enable_thinking {
        if !profile.reasoning_effort.trim().is_empty() {
            body["reasoning_effort"] = serde_json::json!(profile.reasoning_effort.trim());
        }
        if profile.thinking_budget > 0 {
            body["thinking_budget"] = serde_json::json!(profile.thinking_budget);
        }
    }

    let url = format!("{base}/chat/completions");
    let mut req = client.post(url).json(&body);
    if !profile.api_key.trim().is_empty() {
        req = req.bearer_auth(&profile.api_key);
    }

    let resp: serde_json::Value = req
        .send()
        .await
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;

    let text = resp["choices"][0]["message"]["content"]
        .as_str()
        .ok_or_else(|| "解析 AI 响应失败".to_string())?
        .trim()
        .to_string();
    if text.is_empty() {
        Err("AI 返回为空".to_string())
    } else {
        Ok(text)
    }
}

/// 对指定条目生成摘要或标签建议。
///
/// `kind`：`summary`（默认）/ `tags`。
#[tauri::command]
pub async fn ai_suggest(
    state: State<'_, Arc<AppState>>,
    id: i64,
    kind: String,
) -> Result<String, String> {
    let settings = state.settings.lock().unwrap().clone();
    if !settings.ai_enabled {
        return Err("AI 助手未开启".to_string());
    }
    if crate::crypto::is_locked(&state) {
        return Err("凭据已锁定，请先在设置中解锁".to_string());
    }

    let content = {
        let conn = state.db.lock().unwrap();
        let entry = db::get_entry(&conn, id).map_err(|e| e.to_string())?;
        entry.ok_or_else(|| "条目不存在".to_string())?.content
    };
    let content: String = content.chars().take(CONTENT_LIMIT).collect();
    if content.trim().is_empty() {
        return Err("条目内容为空，无法生成建议".to_string());
    }

    chat(&settings, AiKind::from_str(&kind), &content).await
}
