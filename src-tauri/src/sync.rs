//! R3 WebDAV 条目同步（首版：全量上传 + 远端条目并入本地）。
//!
//! ④档骨架（高风险后置）：E2E 端到端加密云同步暂未落地。预留方向——条目先经
//! 端到端加密再上云，云端/服务端仅见密文；会话密钥由本机口令/设备密钥派生，
//! 公钥加密会话密钥，私钥永不离机。对应预留字段见 settings.e2e_*。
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

/// 执行一次同步：先并入远端新增；`full_snapshot` 为 true 时再把本地完整记录覆盖上传。
async fn run_sync(state: &Arc<AppState>, full_snapshot: bool) -> Result<SyncReport, String> {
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
    let now = models::now_millis();
    let uploaded = if full_snapshot {
        let n = upload_all(state, &url, &user, &pass).await?;
        n
    } else {
        0
    };

    // 回写并入/上传时间戳并持久化本地配置。
    {
        let mut s = state.settings.lock().unwrap();
        s.sync_last_at = now;
        if full_snapshot {
            s.sync_last_push_at = now;
        }
        let _ = crate::settings::save(&state.data_dir, &s);
    }

    Ok(SyncReport {
        uploaded,
        imported,
        skipped,
        last_at: now,
        message: String::new(),
    })
}

/// 手动触发一次同步（始终全量上传）。
#[tauri::command]
pub async fn sync_now(state: State<'_, Arc<AppState>>) -> Result<SyncReport, String> {
    run_sync(&state, true).await
}

/// 供 MQTT 等通道触发的远端并入入口：只并入远端增量，不做全量覆盖上传。
pub async fn trigger_remote_sync(state: &Arc<AppState>) -> Result<SyncReport, String> {
    run_sync(state, false).await
}

/// 后台自动同步调度：每 30 秒唤醒一次。拉取并入按 `sync_interval_min` 到期；
/// 全量快照上传按 `sync_snapshot_interval_min` 到期，二者独立判断。
pub fn spawn_auto_sync(app: AppHandle, state: Arc<AppState>) {
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(30));
        let now = models::now_millis();
        let (due_pull, due_push) = {
            let s = state.settings.lock().unwrap().clone();
            let enabled = s.sync_auto && !s.sync_webdav_url.trim().is_empty();
            let pull = enabled
                && (s.sync_last_at == 0
                    || now - s.sync_last_at >= s.sync_interval_min * 60_000);
            let push = enabled
                && (s.sync_last_push_at == 0
                    || now - s.sync_last_push_at
                        >= s.sync_snapshot_interval_min.clamp(1, 1440) * 60_000);
            (pull, push)
        };
        if !due_pull {
            continue;
        }
        if let Err(e) = tauri::async_runtime::block_on(run_sync(&state, due_push)) {
            let _ = app.emit("sync-error", e);
        }
    });
}
