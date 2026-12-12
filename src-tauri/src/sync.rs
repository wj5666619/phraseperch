//! R3 WebDAV 条目同步（首版：全量上传 + 远端条目并入本地）。
//!
//! 同步文件：`<webdav_url>/<dir>/clipboard.json`，内容为 ClipboardEntry 数组。
//! 合并策略：本地已存在同 id 的条目跳过（不覆盖），远端新增条目并入本地；
//! 图片/缩略图/图标为本地磁盘路径，首版不随同步传输二进制。

use crate::db;
use crate::models::{self, ClipboardEntry};
use crate::state::AppState;
use serde::Serialize;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, State};

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SyncReport {
    /// 本次上传到远端的本地条目数
    pub uploaded: usize,
    /// 从远端并入本地的新增条目数
    pub imported: usize,
    /// 远端与本地重复、跳过的条目数
    pub skipped: usize,
    /// 上次成功同步的 Unix 毫秒时间戳
    pub last_at: i64,
    /// 结果提示（空 = 成功）
    pub message: String,
}

fn remote_url(base: &str, dir: &str) -> String {
    let base = base.trim_end_matches('/');
    let dir = dir.trim_matches('/');
    let dir = if dir.is_empty() { "phraseperch" } else { dir };
    format!("{base}/{dir}/clipboard.json")
}

fn http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())
}

/// 拉取远端条目并入本地；返回 (新增, 跳过)。远端尚无备份（404）视为空备份。
async fn download_merge(
    state: &Arc<AppState>,
    url: &str,
    user: &str,
    pass: &str,
) -> Result<(usize, usize), String> {
    let client = http_client()?;
    let resp = client
        .get(url)
        .basic_auth(user, Some(pass))
        .send()
        .await
        .map_err(|e| e.to_string())?;

    let status = resp.status();
    if status.as_u16() == 404 {
        return Ok((0, 0));
    }
    if !status.is_success() {
        return Err(format!("WebDAV 返回 {status}"));
    }
    let body = resp.text().await.map_err(|e| e.to_string())?;
    let remote: Vec<ClipboardEntry> = serde_json::from_str(&body).unwrap_or_default();

    // 解析完成后再加锁写库，避免连接句柄跨 await。
    let conn = state.db.lock().unwrap();
    let mut imported = 0usize;
    let mut skipped = 0usize;
    for e in remote {
        match db::get_entry(&conn, e.id) {
            Ok(Some(_)) => skipped += 1,
            Ok(None) => {
                if db::insert_entry(&conn, &e).is_ok() {
                    imported += 1;
                } else {
                    skipped += 1;
                }
            }
            Err(_) => skipped += 1,
        }
    }
    Ok((imported, skipped))
}

/// 上传本地全量条目覆盖远端备份。返回上传条数。
async fn upload_all(
    state: &Arc<AppState>,
    url: &str,
    user: &str,
    pass: &str,
) -> Result<usize, String> {
    let entries = {
        let conn = state.db.lock().unwrap();
        db::list_entries(
            &conn,
            None,
            None,
            None,
            false,
            None,
            None,
            None,
            true,
            i64::MAX,
            0,
        )
        .map_err(|e| e.to_string())?
    };
    let count = entries.len();
    let body = serde_json::to_string(&entries).map_err(|e| e.to_string())?;

    let client = http_client()?;
    let resp = client
        .put(url)
        .basic_auth(user, Some(pass))
        .header("Content-Type", "application/json")
        .body(body)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("WebDAV 返回 {}", resp.status()));
    }
    Ok(count)
}

/// 执行一次同步：先并入远端新增，再全量上传本地，回写 sync_last_at。
async fn run_sync(state: &Arc<AppState>) -> Result<SyncReport, String> {
    if crate::crypto::is_locked(state) {
        return Err("凭据已锁定，请先在设置中解锁".to_string());
    }
    let settings = state.settings.lock().unwrap().clone();
    if settings.sync_webdav_url.trim().is_empty() {
        return Err("未配置 WebDAV 地址".to_string());
    }
    let url = remote_url(&settings.sync_webdav_url, &settings.sync_dir);
    let user = settings.sync_username.clone();
    let pass = settings.sync_password.clone();

    let (imported, skipped) = download_merge(state, &url, &user, &pass).await?;
    let uploaded = upload_all(state, &url, &user, &pass).await?;
    let last_at = models::now_millis();

    // 回写 last_at 并持久化本地配置。
    {
        let mut s = state.settings.lock().unwrap();
        s.sync_last_at = last_at;
        let _ = crate::settings::save(&state.data_dir, &s);
    }

    Ok(SyncReport {
        uploaded,
        imported,
        skipped,
        last_at,
        message: String::new(),
    })
}

/// 手动触发一次同步。
#[tauri::command]
pub async fn sync_now(state: State<'_, Arc<AppState>>) -> Result<SyncReport, String> {
    run_sync(&state).await
}

/// 供 MQTT 等通道触发的远端并入入口（与手动同步同一链路）。
pub async fn trigger_remote_sync(state: &Arc<AppState>) -> Result<SyncReport, String> {
    run_sync(state).await
}

/// 后台自动同步调度：每 30 秒唤醒一次，满足开关与间隔条件即触发同步。
pub fn spawn_auto_sync(app: AppHandle, state: Arc<AppState>) {
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(30));
        let due = {
            let s = state.settings.lock().unwrap().clone();
            s.sync_auto
                && !s.sync_webdav_url.trim().is_empty()
                && (s.sync_last_at == 0
                    || models::now_millis() - s.sync_last_at
                        >= s.sync_interval_min * 60_000)
        };
        if !due {
            continue;
        }
        if let Err(e) = tauri::async_runtime::block_on(run_sync(&state)) {
            let _ = app.emit("sync-error", e);
        }
    });
}
