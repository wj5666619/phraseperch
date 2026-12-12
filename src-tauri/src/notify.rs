/// 系统通知辅助：按 Settings 总开关决定是否推送，避免空状态下打扰。

use crate::state::AppState;
use std::sync::Arc;
use tauri::AppHandle;
use tauri_plugin_notification::NotificationExt;

/// 推送一条系统通知；开关关闭或调用失败时静默忽略。
pub fn show(state: &Arc<AppState>, app: &AppHandle, title: &str, body: &str) {
    let enabled = state
        .settings
        .lock()
        .map(|s| s.notify_enabled)
        .unwrap_or(true);
    if !enabled {
        return;
    }
    let _ = app
        .notification()
        .builder()
        .title(title)
        .body(body)
        .show();
}
