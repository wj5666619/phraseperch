use crate::db;
use crate::state::AppState;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Arc;
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

/// 贴纸窗几何（位置与尺寸），持久化到 data_dir/sticker.json。
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct Geometry {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

fn geometry_path(data_dir: &Path) -> std::path::PathBuf {
    data_dir.join("sticker.json")
}

fn load_geometry(data_dir: &Path) -> Option<Geometry> {
    let s = std::fs::read_to_string(geometry_path(data_dir)).ok()?;
    serde_json::from_str::<Geometry>(&s).ok()
}

fn save_geometry(data_dir: &Path, g: &Geometry) -> Result<(), String> {
    let s = serde_json::to_string(g).map_err(|e| e.to_string())?;
    std::fs::write(geometry_path(data_dir), s).map_err(|e| e.to_string())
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

    let label = format!("sticker-{}", id);
    // 同一图片已开贴纸窗时直接聚焦，避免重复开窗
    if let Some(win) = app.get_webview_window(&label) {
        let _ = win.unminimize();
        let _ = win.set_focus();
        return Ok(());
    }

    let url = format!("index.html#sticker/{}", id);
    let mut builder = WebviewWindowBuilder::new(&app, &label, WebviewUrl::App(url.into()))
        .title("PhrasePerch Sticker")
        .decorations(false)
        .always_on_top(true)
        .transparent(true)
        .resizable(true)
        .skip_taskbar(true);

    match load_geometry(&state.data_dir) {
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

/// 按 label 关闭贴纸窗。
#[tauri::command]
pub fn close_sticker(app: tauri::AppHandle, label: String) -> Result<(), String> {
    if let Some(win) = app.get_webview_window(&label) {
        win.close().map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// 保存贴纸窗位置与尺寸，供下次开窗恢复。
#[tauri::command]
pub fn save_sticker_geometry(
    state: tauri::State<'_, Arc<AppState>>,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<(), String> {
    save_geometry(
        &state.data_dir,
        &Geometry { x, y, width, height },
    )
}
