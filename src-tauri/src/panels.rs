//! 独立面板窗口：设置 / 标签 / 表情 / 条目详情。
//!
//! 单例无边框窗口，复用 `index.html#<panel>` hash 路由分流到对应独立页面；
//! 已存在时聚焦而不是重复开窗。与主列表窗相互独立，可分别拖动 / 关闭。

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

const SETTINGS_LABEL: &str = "settings";
const EMOJI_LABEL: &str = "emoji";
const TAGS_LABEL: &str = "tags";
const DETAIL_LABEL: &str = "detail";
const STICKER_LABEL: &str = "sticker-manager";

/// 打开（或聚焦已存在）的通用单例面板窗口。
fn open_panel(
    app: &AppHandle,
    label: &str,
    url: &str,
    title: &str,
    width: f64,
    height: f64,
    min_w: f64,
    min_h: f64,
) -> Result<(), String> {
    if let Some(win) = app.get_webview_window(label) {
        let _ = win.show();
        let _ = win.set_focus();
        return Ok(());
    }

    let url = WebviewUrl::App(url.into());
    WebviewWindowBuilder::new(app, label, url)
        .title(title)
        .decorations(false)
        .resizable(true)
        .skip_taskbar(false)
        .inner_size(width, height)
        .min_inner_size(min_w, min_h)
        .build()
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// 关闭指定面板窗口（不存在则忽略）。
fn close_panel(app: &AppHandle, label: &str) -> Result<(), String> {
    if let Some(win) = app.get_webview_window(label) {
        win.close().map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn open_settings(app: AppHandle) -> Result<(), String> {
    open_panel(&app, SETTINGS_LABEL, "index.html#settings", "PhrasePerch Settings", 440.0, 620.0, 360.0, 420.0)
}

#[tauri::command]
pub fn close_settings(app: AppHandle) -> Result<(), String> {
    close_panel(&app, SETTINGS_LABEL)
}

#[tauri::command]
pub fn open_emoji(app: AppHandle) -> Result<(), String> {
    open_panel(&app, EMOJI_LABEL, "index.html#emoji", "PhrasePerch Emoji", 360.0, 540.0, 300.0, 360.0)
}

#[tauri::command]
pub fn close_emoji(app: AppHandle) -> Result<(), String> {
    close_panel(&app, EMOJI_LABEL)
}

#[tauri::command]
pub fn open_tags(app: AppHandle) -> Result<(), String> {
    open_panel(&app, TAGS_LABEL, "index.html#tags", "PhrasePerch Tags", 440.0, 620.0, 360.0, 420.0)
}

#[tauri::command]
pub fn close_tags(app: AppHandle) -> Result<(), String> {
    close_panel(&app, TAGS_LABEL)
}

/// 打开条目详情窗；`entry_id` 为当前选中条目，前端据此拉取详情并监听切换事件。
#[tauri::command]
pub fn open_detail(app: AppHandle, entry_id: i64) -> Result<(), String> {
    let url = format!("index.html#detail/{}", entry_id);
    open_panel(&app, DETAIL_LABEL, &url, "PhrasePerch Detail", 380.0, 640.0, 320.0, 420.0)
}

#[tauri::command]
pub fn close_detail(app: AppHandle) -> Result<(), String> {
    close_panel(&app, DETAIL_LABEL)
}

#[tauri::command]
pub fn open_sticker_manager(app: AppHandle) -> Result<(), String> {
    open_panel(&app, STICKER_LABEL, "index.html#sticker-manager", "PhrasePerch Stickers", 440.0, 620.0, 360.0, 420.0)
}

#[tauri::command]
pub fn close_sticker_manager(app: AppHandle) -> Result<(), String> {
    close_panel(&app, STICKER_LABEL)
}
