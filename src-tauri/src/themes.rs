//! 自定义主题包管理（C3 / #7）。
//!
//! 新格式为 TieZ 式 ZIP：包内平铺 `metadata.json`、`theme.css`、可选预览图，
//! 解压后落盘到数据目录 `themes/<store-id>/`。旧版扁平 JSON 包（id/name/skin/accent）
//! 仍可读兼容，但不携带 CSS 覆盖。

use crate::state::AppState;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::State;

const MAX_ARCHIVE_SIZE: u64 = 5 * 1024 * 1024;
const MAX_UNCOMPRESSED: u64 = 2 * 1024 * 1024;
const MAX_CSS_SIZE: usize = 100 * 1024;
const MAX_METADATA_SIZE: usize = 64 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeLocalized {
    #[serde(default)]
    pub zh: Option<String>,
    #[serde(default)]
    pub en: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeMetadata {
    #[serde(default = "default_api_version")]
    pub api_version: u32,
    pub id: String,
    pub name: ThemeLocalized,
    #[serde(default)]
    pub description: Option<ThemeLocalized>,
    #[serde(default)]
    pub category: String,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default)]
    pub supports_custom_background: bool,
    #[serde(default)]
    pub supports_surface_opacity: bool,
    #[serde(default = "default_material")]
    pub window_material: String,
}

/// 已安装主题（返回前端）。`skin`/`accent` 仅旧 JSON 包有值。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledTheme {
    pub id: String,
    pub package_id: String,
    pub name: ThemeLocalized,
    pub description: Option<ThemeLocalized>,
    pub category: String,
    pub version: String,
    pub supports_custom_background: bool,
    pub supports_surface_opacity: bool,
    pub window_material: String,
    #[serde(default)]
    pub skin: String,
    #[serde(default)]
    pub accent: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct LegacyThemePack {
    id: String,
    name: String,
    #[serde(default)]
    skin: String,
    #[serde(default)]
    accent: String,
}

fn default_api_version() -> u32 {
    1
}

fn default_version() -> String {
    "1.0.0".to_string()
}

fn default_material() -> String {
    "none".to_string()
}

fn themes_dir(state: &AppState) -> PathBuf {
    state.data_dir.join("themes")
}

fn safe_id(id: &str) -> String {
    id.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect()
}

fn store_id(package_id: &str) -> String {
    format!("store-{}", package_id)
}

fn validate_package_id(id: &str) -> Result<(), String> {
    let ok = id.len() >= 3
        && id.len() <= 50
        && id.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !id.starts_with("store-");
    if !ok {
        return Err(
            "主题标识需为 3–50 个小写字母、数字或连字符，且不能以 store- 开头".to_string(),
        );
    }
    Ok(())
}

fn validate_css(css: &str, runtime_id: &str) -> Result<(), String> {
    if css.len() > MAX_CSS_SIZE {
        return Err("theme.css 超过 100 KiB".to_string());
    }
    let lower = css.to_ascii_lowercase();
    for forbidden in [
        "@import",
        "javascript:",
        "http:",
        "https:",
        "file:",
        "asset:",
        "//asset.localhost",
    ] {
        if lower.contains(forbidden) {
            return Err(format!("theme.css 包含不允许的内容：{forbidden}"));
        }
    }
    let scope = format!(".theme-{runtime_id}");
    if !css.contains(&scope) {
        return Err(format!("theme.css 必须包含选择器 {scope}"));
    }
    Ok(())
}

/// 解析 ZIP 主题包，返回元数据、CSS 与其余资源文件。
fn read_zip(path: &PathBuf) -> Result<(ThemeMetadata, String, Vec<(String, Vec<u8>)>), String> {
    let archive_size = fs::metadata(path).map_err(|e| e.to_string())?.len();
    if archive_size > MAX_ARCHIVE_SIZE {
        return Err("主题包超过 5 MiB".to_string());
    }

    let file = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("主题包不是有效 ZIP：{e}"))?;

    let mut total: u64 = 0;
    let mut metadata: Option<ThemeMetadata> = None;
    let mut css: Option<String> = None;
    let mut extras: Vec<(String, Vec<u8>)> = Vec::new();

    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|e| format!("无法读取主题包：{e}"))?;
        if entry.is_dir() {
            continue;
        }
        let enclosed = entry.enclosed_name().ok_or("主题包包含不安全路径")?;
        let filename = enclosed
            .file_name()
            .and_then(|v| v.to_str())
            .ok_or("主题包文件名无效")?
            .to_string();

        total = total.saturating_add(entry.size());
        if total > MAX_UNCOMPRESSED {
            return Err("主题包解压后超过 2 MiB".to_string());
        }

        let mut bytes = Vec::with_capacity(entry.size() as usize);
        entry.read_to_end(&mut bytes).map_err(|e| e.to_string())?;

        match filename.as_str() {
            "metadata.json" => {
                if bytes.len() > MAX_METADATA_SIZE {
                    return Err("metadata.json 过大".to_string());
                }
                let meta: ThemeMetadata =
                    serde_json::from_slice(&bytes).map_err(|e| format!("无法读取主题信息：{e}"))?;
                validate_package_id(&meta.id)?;
                metadata = Some(meta);
            }
            "theme.css" => {
                let text = std::str::from_utf8(&bytes)
                    .map_err(|_| "请用 UTF-8 保存样式文件".to_string())?;
                css = Some(text.to_string());
            }
            _ => extras.push((filename, bytes)),
        }
    }

    let meta = metadata.ok_or("缺少 metadata.json")?;
    let css = css.ok_or("缺少 theme.css")?;
    let runtime_id = store_id(&meta.id);
    validate_css(&css, &runtime_id)?;
    Ok((meta, css, extras))
}

fn to_installed(meta: ThemeMetadata, skin: String, accent: String) -> InstalledTheme {
    let package_id = meta.id.clone();
    InstalledTheme {
        id: store_id(&package_id),
        package_id,
        name: meta.name,
        description: meta.description,
        category: meta.category,
        version: meta.version,
        supports_custom_background: meta.supports_custom_background,
        supports_surface_opacity: meta.supports_surface_opacity,
        window_material: meta.window_material,
        skin,
        accent,
    }
}

/// 列出全部已安装主题包；损坏文件跳过。
#[tauri::command]
pub fn list_themes(state: State<'_, Arc<AppState>>) -> Vec<InstalledTheme> {
    let dir = themes_dir(&state);
    let mut packs = Vec::new();
    let Ok(entries) = fs::read_dir(&dir) else {
        return packs;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            // 新格式：<store-id>/metadata.json + theme.css
            let meta_path = path.join("metadata.json");
            let Ok(raw) = fs::read_to_string(&meta_path) else {
                continue;
            };
            let Ok(meta) = serde_json::from_str::<ThemeMetadata>(&raw) else {
                continue;
            };
            if validate_package_id(&meta.id).is_err() {
                continue;
            }
            packs.push(to_installed(meta, String::new(), String::new()));
        } else if path.extension().and_then(|e| e.to_str()) == Some("json") {
            // 旧格式：<id>.json（skin/accent 映射）
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            let Ok(legacy) = serde_json::from_str::<LegacyThemePack>(&text) else {
                continue;
            };
            if legacy.id.trim().is_empty() || legacy.name.trim().is_empty() {
                continue;
            }
            let meta = ThemeMetadata {
                api_version: 1,
                id: legacy.id.clone(),
                name: ThemeLocalized {
                    zh: Some(legacy.name.clone()),
                    en: None,
                },
                description: None,
                category: "other".to_string(),
                version: default_version(),
                supports_custom_background: false,
                supports_surface_opacity: false,
                window_material: default_material(),
            };
            packs.push(to_installed(meta, legacy.skin, legacy.accent));
        }
    }
    packs.sort_by(|a, b| {
        let an = a.name.zh.clone().or(a.name.en.clone()).unwrap_or_default();
        let bn = b.name.zh.clone().or(b.name.en.clone()).unwrap_or_default();
        an.cmp(&bn)
    });
    packs
}

/// 导入主题包：.zip 按新格式解压落盘；.json 兼容旧格式。
#[tauri::command]
pub fn install_theme(
    state: State<'_, Arc<AppState>>,
    src_path: String,
) -> Result<InstalledTheme, String> {
    let path = PathBuf::from(&src_path);
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase());

    match ext.as_deref() {
        Some("zip") => {
            let (meta, css, extras) = read_zip(&path)?;
            let runtime_id = store_id(&meta.id);
            let root = themes_dir(&state);
            fs::create_dir_all(&root).map_err(|e| format!("创建主题目录失败：{e}"))?;
            let dest = root.join(&runtime_id);
            let _ = fs::remove_dir_all(&dest);
            fs::create_dir_all(&dest).map_err(|e| format!("创建主题目录失败：{e}"))?;

            let metadata_bytes =
                serde_json::to_vec_pretty(&meta).map_err(|e| e.to_string())?;
            fs::write(dest.join("metadata.json"), metadata_bytes)
                .map_err(|e| format!("写入主题元数据失败：{e}"))?;
            fs::write(dest.join("theme.css"), css)
                .map_err(|e| format!("写入主题样式失败：{e}"))?;
            for (filename, bytes) in extras {
                // 仅保留安全的平铺文件名，禁止嵌套目录与路径穿越
                let safe = safe_id(&filename);
                if !safe.is_empty() {
                    let _ = fs::write(dest.join(&safe), bytes);
                }
            }
            Ok(to_installed(meta, String::new(), String::new()))
        }
        Some("json") => {
            let text = fs::read_to_string(&path)
                .map_err(|e| format!("读取主题包失败：{e}"))?;
            let legacy: LegacyThemePack =
                serde_json::from_str(&text).map_err(|e| format!("主题包格式不正确：{e}"))?;
            if legacy.id.trim().is_empty() || legacy.name.trim().is_empty() {
                return Err("主题包缺少 id 或 name 字段".to_string());
            }
            let safe = safe_id(&legacy.id);
            if safe.is_empty() {
                return Err("主题包 id 包含非法字符".to_string());
            }
            let dir = themes_dir(&state);
            fs::create_dir_all(&dir).map_err(|e| format!("创建主题目录失败：{e}"))?;
            let target = dir.join(format!("{safe}.json"));
            let out = serde_json::to_string_pretty(&legacy).map_err(|e| e.to_string())?;
            fs::write(&target, out).map_err(|e| format!("写入主题包失败：{e}"))?;
            let meta = ThemeMetadata {
                api_version: 1,
                id: legacy.id,
                name: ThemeLocalized {
                    zh: Some(legacy.name),
                    en: None,
                },
                description: None,
                category: "other".to_string(),
                version: default_version(),
                supports_custom_background: false,
                supports_surface_opacity: false,
                window_material: default_material(),
            };
            Ok(to_installed(meta, legacy.skin, legacy.accent))
        }
        _ => Err("仅支持 .zip 主题包或旧版 .json 主题包".to_string()),
    }
}

/// 卸载（删除）指定主题包；兼容目录与旧 JSON 文件。
#[tauri::command]
pub fn uninstall_theme(state: State<'_, Arc<AppState>>, id: String) -> Result<(), String> {
    let dir = themes_dir(&state);
    // 新格式目录（store-id）
    let safe = safe_id(&id);
    let dir_target = dir.join(&safe);
    if dir_target.is_dir() {
        fs::remove_dir_all(&dir_target).map_err(|e| format!("删除主题失败：{e}"))?;
        return Ok(());
    }
    // 旧格式 JSON 文件
    let file_target = dir.join(format!("{safe}.json"));
    if file_target.exists() {
        fs::remove_file(&file_target).map_err(|e| format!("删除主题失败：{e}"))?;
    }
    Ok(())
}

/// 读取已安装主题的 CSS（供前端注入 `<style>`）。
#[tauri::command]
pub fn get_installed_theme_css(
    state: State<'_, Arc<AppState>>,
    theme_id: String,
) -> Result<String, String> {
    let safe = safe_id(&theme_id);
    if safe.is_empty() {
        return Err("主题标识非法".to_string());
    }
    let css_path = themes_dir(&state).join(safe).join("theme.css");
    fs::read_to_string(&css_path).map_err(|e| format!("读取主题样式失败：{e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_id_rules() {
        assert!(validate_package_id("demo").is_ok());
        assert!(validate_package_id("my-theme-1").is_ok());
        assert!(validate_package_id("Abc").is_err());
        assert!(validate_package_id("store-demo").is_err());
        assert!(validate_package_id("ab").is_err());
        assert!(validate_package_id("has_underscore").is_err());
    }

    #[test]
    fn css_scope_and_forbidden() {
        let runtime = store_id("demo");
        let ok = format!(".theme-{runtime} {{ --accent: #888; }}");
        assert!(validate_css(&ok, &runtime).is_ok());

        let missing_scope = ".other { --accent: #888; }";
        assert!(validate_css(missing_scope, &runtime).is_err());

        for bad in [
            "@import url(\"x.css\");",
            "a { background: url(https://x/a.png); }",
            "a { background: url(http://x/a.png); }",
            "a { background: url(file:///x/a.png); }",
            "a { color: javascript:alert(1); }",
        ] {
            assert!(validate_css(&format!(".theme-{runtime} {{ {bad} }}"), &runtime).is_err());
        }
    }
}
