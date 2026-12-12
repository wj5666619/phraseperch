use crate::db;
use crate::state::AppState;
use std::sync::Arc;
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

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
    WebviewWindowBuilder::new(&app, &label, WebviewUrl::App(url.into()))
        .title("PhrasePerch Sticker")
        .decorations(false)
        .always_on_top(true)
        .transparent(true)
        .resizable(true)
        .skip_taskbar(true)
        .inner_size(320.0, 320.0)
        .build()
        .map_err(|e| e.to_string())?;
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
