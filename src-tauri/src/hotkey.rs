use crate::commands;
use crate::state::AppState;
use std::sync::Arc;
use std::str::FromStr;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

fn toggle_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let visible = w.is_visible().unwrap_or(false);
        if visible {
            let _ = w.hide();
        } else {
            let _ = w.show();
            let _ = w.set_focus();
            // 呼出后把焦点交给搜索框（前端 focus-search 事件校验可见性后聚焦）
            let _ = app.emit("focus-search", ());
        }
    }
}

fn focus_search(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.set_focus();
    }
    let _ = app.emit("focus-search", ());
}

/// 触发一次队列粘贴，并把最新队列同步给前端。
fn trigger_paste(app: &AppHandle, plain: bool) {
    let state = app.state::<Arc<AppState>>().inner().clone();
    // 粘贴提示音事件已在 paste_next_inner 内部于隐藏面板前发出，这里不再重复 emit。
    let _ = commands::paste_next_inner(app, &state, plain);
    let queue = state.queue.lock().unwrap().clone();
    let _ = app.emit("queue-changed", queue);
}

/// 只复制最近一条条目到剪贴板，不执行粘贴注入。
fn copy_only(app: &AppHandle) {
    let state = app.state::<Arc<AppState>>().inner().clone();
    // 复制成功后通知前端按「复制提示音」开关与音量发声
    if commands::copy_latest_to_clipboard(&state).is_ok() {
        let _ = app.emit("audio-feedback", serde_json::json!({ "kind": "copy" }));
    }
}

/// 绑定单个快捷键；字符串解析失败或被占用时返回 false，不影响其他热键。
fn bind<F: Fn(&AppHandle) + Send + Sync + 'static>(
    app: &AppHandle,
    accel: &str,
    handler: F,
) -> bool {
    let shortcut = match Shortcut::from_str(accel.trim()) {
        Ok(s) => s,
        Err(_) => return false,
    };
    let result = app.global_shortcut().on_shortcut(shortcut, move |app, _, event| {
        if event.state != ShortcutState::Pressed {
            return;
        }
        handler(app);
    });
    result.is_ok()
}

/// 按当前设置重新注册全部全局热键；先注销旧的，避免重复回调。
/// 收集注册失败（解析失败或被其他程序占用）的字段名，广播给前端。
pub fn register_all(app: &AppHandle) {
    let _ = app.global_shortcut().unregister_all();
    let settings = app.state::<Arc<AppState>>().inner().settings.lock().unwrap().clone();
    let mut failed: Vec<String> = Vec::new();

    if !settings.hotkey.trim().is_empty() && !bind(app, &settings.hotkey, |a| toggle_main(a)) {
        failed.push("hotkey".into());
    }
    if !settings.sequential_hotkey.trim().is_empty()
        && !bind(app, &settings.sequential_hotkey, |a| trigger_paste(a, false))
    {
        failed.push("sequential_hotkey".into());
    }
    if !settings.plain_paste_hotkey.trim().is_empty()
        && !bind(app, &settings.plain_paste_hotkey, |a| trigger_paste(a, true))
    {
        failed.push("plain_paste_hotkey".into());
    }
    if !settings.search_hotkey.trim().is_empty() && !bind(app, &settings.search_hotkey, |a| focus_search(a)) {
        failed.push("search_hotkey".into());
    }
    if !settings.copy_only_hotkey.trim().is_empty()
        && !bind(app, &settings.copy_only_hotkey, |a| copy_only(a))
    {
        failed.push("copy_only_hotkey".into());
    }
    if !settings.quick_hotkey.trim().is_empty()
        && !bind(app, &settings.quick_hotkey, |a| {
            let _ = crate::quick::quick_show(a.clone());
        })
    {
        failed.push("quick_hotkey".into());
    }
    if settings.takeover_win_v {
        let _ = bind(app, "Meta+V", |a| focus_search(a));
    }

    let _ = app.emit("hotkey-failed", failed);
}
