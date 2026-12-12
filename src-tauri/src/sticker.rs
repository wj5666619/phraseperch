use crate::db;
use crate::state::AppState;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

/// 贴纸窗几何（位置与尺寸），按条目 id 分别持久化到 data_dir/sticker.json。
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct Geometry {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

type GeometryMap = HashMap<String, Geometry>;

fn geometry_path(data_dir: &Path) -> std::path::PathBuf {
    data_dir.join("sticker.json")
}

fn load_map(data_dir: &Path) -> GeometryMap {
    std::fs::read_to_string(geometry_path(data_dir))
        .ok()
        .and_then(|s| serde_json::from_str::<GeometryMap>(&s).ok())
        .unwrap_or_default()
}

fn load_geometry(data_dir: &Path, id: i64) -> Option<Geometry> {
    load_map(data_dir).get(&id.to_string()).copied()
}

fn save_geometry(data_dir: &Path, id: i64, g: &Geometry) -> Result<(), String> {
    let mut map = load_map(data_dir);
    map.insert(id.to_string(), *g);
    let s = serde_json::to_string(&map).map_err(|e| e.to_string())?;
    std::fs::write(geometry_path(data_dir), s).map_err(|e| e.to_string())
}

/// 删除条目后移除其残留几何映射；映射为空时不写空文件。
pub fn prune_geometry(data_dir: &Path, id: i64) {
    let mut map = load_map(data_dir);
    if map.remove(&id.to_string()).is_some() {
        if let Ok(s) = serde_json::to_string(&map) {
            let _ = std::fs::write(geometry_path(data_dir), s);
        }
    }
}

/// 清空历史时整体删除几何缓存文件。
pub fn clear_geometries(data_dir: &Path) {
    let _ = std::fs::remove_file(geometry_path(data_dir));
}

/// 为图片条目打开一个置顶、无边框、透明的贴纸小窗。
#[tauri::command]
pub fn open_sticker(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<AppState>>,
    id: i64,
) -> Result<(), String> {
    let conn = state.db.lock().unwrap();
    let entry = db::get_entry(&conn, id).map_err(|e| e.to_string())?;
    let entry = entry.ok_or_else(|| "entry not found".to_string())?;
    if entry.content_type != "image" {
        return Err("not an image entry".to_string());
    }

    // label 加纳秒后缀，允许同条目重复开多个贴纸窗；几何仍按条目记忆。
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let label = format!("sticker-{}-{}", id, nanos);

    let url = format!("index.html#sticker/{}", id);
    let mut builder = WebviewWindowBuilder::new(&app, &label, WebviewUrl::App(url.into()))
        .title("PhrasePerch Sticker")
        .decorations(false)
        .always_on_top(true)
        .transparent(true)
        .resizable(true)
        .skip_taskbar(true)
        .min_inner_size(120.0, 100.0);

    match load_geometry(&state.data_dir, id) {
        Some(g) => {
            let w = g.width.clamp(160.0, 1200.0);
            let h = g.height.clamp(160.0, 1200.0);
            builder = builder.position(g.x, g.y).inner_size(w, h);
        }
        None => {
            builder = builder.inner_size(320.0, 320.0);
        }
    }

    builder.build().map_err(|e| e.to_string())?;
    Ok(())
}

/// 将贴纸条目图片另存到目标路径（前端保存对话框给出）。
#[tauri::command]
pub fn save_sticker_image(
    state: tauri::State<'_, Arc<AppState>>,
    id: i64,
    target: String,
) -> Result<(), String> {
    let conn = state.db.lock().unwrap();
    let entry = db::get_entry(&conn, id).map_err(|e| e.to_string())?;
    let entry = entry.ok_or_else(|| "entry not found".to_string())?;
    if entry.content_type != "image" {
        return Err("not an image entry".to_string());
    }
    let src = std::path::PathBuf::from(&entry.content);
    if !src.is_file() {
        return Err("source image not found".to_string());
    }
    std::fs::copy(&src, &target).map_err(|e| e.to_string())?;
    Ok(())
}

/// 按 label 关闭贴纸窗。
#[tauri::command]
pub fn close_sticker(app: tauri::AppHandle, label: String) -> Result<(), String> {
    if let Some(win) = app.get_webview_window(&label) {
        win.close().map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// 保存指定条目贴纸窗的位置与尺寸，供下次开窗恢复。
#[tauri::command]
pub fn save_sticker_geometry(
    state: tauri::State<'_, Arc<AppState>>,
    id: i64,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<(), String> {
    save_geometry(
        &state.data_dir,
        id,
        &Geometry { x, y, width, height },
    )
}

/// 当前打开的贴纸窗快照，供集中管理面板展示。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StickerInfo {
    label: String,
    entry_id: i64,
    preview: String,
    always_on_top: bool,
}

/// 枚举所有 label 前缀为 `sticker-` 的贴纸窗。
#[tauri::command]
pub fn list_stickers(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<AppState>>,
) -> Result<Vec<StickerInfo>, String> {
    let conn = state.db.lock().unwrap();
    let mut out = Vec::new();
    for (label, win) in app.webview_windows() {
        let label = label.to_string();
        if !label.starts_with("sticker-") {
            continue;
        }
        let entry_id: i64 = label
            .split('-')
            .nth(1)
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        let preview = db::get_entry(&conn, entry_id)
            .ok()
            .flatten()
            .map(|e| e.preview)
            .unwrap_or_default();
        let always_on_top = win.is_always_on_top().unwrap_or(false);
        out.push(StickerInfo { label, entry_id, preview, always_on_top });
    }
    Ok(out)
}

/// 聚焦并前置指定贴纸窗。
#[tauri::command]
pub fn focus_sticker(app: tauri::AppHandle, label: String) -> Result<(), String> {
    if let Some(win) = app.get_webview_window(&label) {
        let _ = win.show();
        let _ = win.set_focus();
    }
    Ok(())
}

/// 切换指定贴纸窗的置顶状态，返回切换后的结果。
#[tauri::command]
pub fn toggle_sticker_pin(app: tauri::AppHandle, label: String) -> Result<bool, String> {
    let win = app
        .get_webview_window(&label)
        .ok_or_else(|| "sticker not found".to_string())?;
    let current = win.is_always_on_top().map_err(|e| e.to_string())?;
    let next = !current;
    win.set_always_on_top(next).map_err(|e| e.to_string())?;
    Ok(next)
}

/// 关闭当前所有贴纸窗。
#[tauri::command]
pub fn close_all_stickers(app: tauri::AppHandle) -> Result<(), String> {
    for (label, win) in app.webview_windows() {
        if label.starts_with("sticker-") {
            let _ = win.close();
        }
    }
    Ok(())
}
