use crate::models::{AiProfile, Settings};
use std::fs;
use std::path::Path;

/// 旧单组 AI 配置迁移到多档案列表：仅在档案列表为空且旧地址非空时补一条默认档案。
fn migrate_legacy(s: &mut Settings) {
    if !s.ai_profiles.is_empty() {
        return;
    }
    if s.ai_base_url.trim().is_empty() && s.ai_model.trim().is_empty() {
        return;
    }
    let id = uuid::Uuid::new_v4().to_string();
    s.ai_profiles.push(AiProfile {
        id: id.clone(),
        name: "默认档案".to_string(),
        provider: s.ai_provider.clone(),
        base_url: s.ai_base_url.clone(),
        api_key: s.ai_api_key.clone(),
        model: s.ai_model.clone(),
        enable_thinking: false,
        reasoning_effort: String::new(),
        thinking_budget: 0,
    });
    s.ai_active_profile = id;
}

pub fn load(data_dir: &Path) -> Settings {
    let p = data_dir.join("settings.json");
    let mut settings: Settings = match fs::read_to_string(p) {
        Ok(s) => serde_json::from_str(&s).unwrap_or_default(),
        Err(_) => Settings::default(),
    };
    migrate_legacy(&mut settings);
    settings
}

pub fn save(data_dir: &Path, settings: &Settings) -> Result<(), String> {
    let p = data_dir.join("settings.json");
    let s = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    fs::write(p, s).map_err(|e| e.to_string())
}
