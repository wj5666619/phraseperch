use crate::classify;
use crate::db;
use crate::state::AppState;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

/// 监听最长时长：超时后停止跟踪并清理临时文件。
const WATCH_TIMEOUT_SECS: u64 = 3600;

/// 注册外部编辑器临时文件监听：文件变更即回写条目并广播刷新事件。
pub fn register(app: AppHandle, state: Arc<AppState>, id: i64, path: std::path::PathBuf) {
    // 取消同条目旧监听，避免重复轮询
    if let Some((old_path, old_cancel)) = state.external.lock().unwrap().remove(&id) {
        old_cancel.store(true, Ordering::Relaxed);
        let _ = std::fs::remove_file(&old_path);
    }

    let cancel = Arc::new(AtomicBool::new(false));
    state
        .external
        .lock()
        .unwrap()
        .insert(id, (path.clone(), cancel.clone()));

    std::thread::spawn(move || {
        let mut last_mtime = std::fs::metadata(&path)
            .ok()
            .and_then(|m| m.modified().ok());
        let start = Instant::now();

        loop {
            std::thread::sleep(Duration::from_millis(1500));

            if cancel.load(Ordering::Relaxed) {
                break;
            }
            if start.elapsed().as_secs() >= WATCH_TIMEOUT_SECS {
                break;
            }
            if !path.exists() {
                break;
            }

            let mtime = std::fs::metadata(&path)
                .ok()
                .and_then(|m| m.modified().ok());
            if mtime == last_mtime {
                continue;
            }
            last_mtime = mtime;

            if let Ok(text) = std::fs::read_to_string(&path) {
                let trimmed = text.trim().to_string();
                if trimmed.is_empty() {
                    continue;
                }
                let preview = classify::preview(&trimmed, 120);
                let updated = {
                    let conn = state.db.lock().unwrap();
                    if db::get_entry(&conn, id).ok().is_some() {
                        let _ = db::update_content(&conn, id, &trimmed, &preview);
                        db::get_entry(&conn, id).ok().flatten()
                    } else {
                        None
                    }
                };
                if let Some(entry) = updated {
                    let _ = app.emit("entry-updated", &entry);
                }
            }
        }

        let mut map = state.external.lock().unwrap();
        map.remove(&id);
        let _ = std::fs::remove_file(&path);
    });
}

/// 取消指定条目的监听并清理临时文件（条目被删除时调用）。
pub fn cancel_watch(state: &AppState, id: i64) {
    let mut map = state.external.lock().unwrap();
    if let Some((path, cancel)) = map.remove(&id) {
        cancel.store(true, Ordering::Relaxed);
        let _ = std::fs::remove_file(&path);
    }
}
