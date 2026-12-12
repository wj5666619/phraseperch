//! 紧凑预览小窗（C 档后置项）。
//!
//! 单例无边框置顶窄窗，独立 Webview 路由 `index.html#preview`，
//! 竖排展示最近条目，点击复制 / 双击粘贴，Esc 关闭。

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

const PREVIEW_LABEL: &str = "preview";

/// 打开（或聚焦已存在的）紧凑预览小窗。
#[tauri::command]
pub fn open_preview(app: AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window(PREVIEW_LABEL) {
        let _ = win.show();
        let _ = win.set_focus();
        return Ok(());
    }

    let url = WebviewUrl::App("index.html#preview".into());
    WebviewWindowBuilder::new(&app, PREVIEW_LABEL, url)
        .title("PhrasePerch Preview")
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(true)
        .inner_size(260.0, 380.0)
        .min_inner_size(200.0, 240.0)
        .build()
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// 关闭预览小窗。
#[tauri::command]
pub fn close_preview(app: AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window(PREVIEW_LABEL) {
        win.close().map_err(|e| e.to_string())?;
    }
    Ok(())
}
