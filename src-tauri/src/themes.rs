//! 自定义主题包管理（C3）。
//!
//! 主题包以 JSON 文件存放在数据目录 `themes/` 下，记录主题标识、显示名、
//! 映射到的内置皮肤与强调色。内置皮肤由前端内置列表提供，不在此序列化。

use crate::state::AppState;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::State;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemePack {
    pub id: String,
    pub name: String,
    /// 映射到的内置皮肤标识（glass/paper/...），空沿用 glass。
    #[serde(default)]
    pub skin: String,
    /// 强调色 `#rrggbb`，空沿用皮肤默认。
    #[serde(default)]
    pub accent: String,
}

fn themes_dir(state: &AppState) -> PathBuf {
    state.data_dir.join("themes")
}

/// 安全化主题标识：仅保留字母数字、短横线与下划线，避免路径穿越。
fn safe_id(id: &str) -> String {
    id.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect()
}

/// 列出全部已安装自定义主题包；损坏文件跳过。
#[tauri::command]
pub fn list_themes(state: State<'_, Arc<AppState>>) -> Vec<ThemePack> {
    let dir = themes_dir(&state);
    let mut packs = Vec::new();
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return packs;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        if let Ok(pack) = serde_json::from_str::<ThemePack>(&text) {
            packs.push(pack);
        }
    }
    packs.sort_by(|a, b| a.name.cmp(&b.name));
    packs
}

/// 从外部文件导入主题包到数据目录；校验结构后落盘。
#[tauri::command]
pub fn install_theme(
    state: State<'_, Arc<AppState>>,
    src_path: String,
) -> Result<ThemePack, String> {
    let text = std::fs::read_to_string(&src_path)
        .map_err(|e| format!("读取主题包失败：{e}"))?;
    let pack = serde_json::from_str::<ThemePack>(&text)
        .map_err(|e| format!("主题包格式不正确：{e}"))?;
    if pack.id.trim().is_empty() || pack.name.trim().is_empty() {
        return Err("主题包缺少 id 或 name 字段".to_string());
    }

    let dir = themes_dir(&state);
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建主题目录失败：{e}"))?;
    let safe = safe_id(&pack.id);
    if safe.is_empty() {
        return Err("主题包 id 包含非法字符".to_string());
    }
    let target = dir.join(format!("{safe}.json"));
    let out = serde_json::to_string_pretty(&pack).map_err(|e| e.to_string())?;
    std::fs::write(&target, out).map_err(|e| format!("写入主题包失败：{e}"))?;
    Ok(pack)
}

/// 卸载（删除）指定自定义主题包。
#[tauri::command]
pub fn uninstall_theme(state: State<'_, Arc<AppState>>, id: String) -> Result<(), String> {
    let safe = safe_id(&id);
    if safe.is_empty() {
        return Err("主题包 id 非法".to_string());
    }
    let target = themes_dir(&state).join(format!("{safe}.json"));
    if target.exists() {
        std::fs::remove_file(&target).map_err(|e| format!("删除主题包失败：{e}"))?;
    }
    Ok(())
}
