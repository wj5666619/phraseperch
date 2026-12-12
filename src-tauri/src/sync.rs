//! R3 WebDAV 条目同步（全量快照上传 + 远端条目并入本地 + 图片二进制随行）。
//!
//! ④档骨架（高风险后置）：E2E 端到端加密云同步暂未落地。预留方向——条目先经
//! 端到端加密再上云，云端/服务端仅见密文；会话密钥由本机口令/设备密钥派生，
//! 公钥加密会话密钥，私钥永不离机。对应预留字段见 settings.e2e_*。
//!
//! 同步文件：`<webdav_url>/<dir>/clipboard.json`，内容为 ClipboardEntry 数组；
//! 图片二进制落在 `<dir>/images/<指纹>.png`，按内容指纹命名、天然去重。
//! 合并策略：同 id 按时间戳取舍；远端图片在本地缺失时回补落盘，并把条目路径
//! 改写为本机路径（上传机的绝对路径在对端不可用）。

use crate::db;
use crate::models::{self, ClipboardEntry};
use crate::state::AppState;
use serde::Serialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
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
    /// 本次随快照上传到远端的图片文件数（原图 + 缩略图，按指纹去重）
    pub images: usize,
    /// 上次成功同步的 Unix 毫秒时间戳
    pub last_at: i64,
    /// 结果提示（空 = 成功）
    pub message: String,
}

/// 远端备份目录基址（clipboard.json 与 images/ 子目录都挂在它下面）。
fn base_dir_url(base: &str, dir: &str) -> String {
    let base = base.trim_end_matches('/');
    let dir = dir.trim_matches('/');
    let dir = if dir.is_empty() { "phraseperch" } else { dir };
    format!("{base}/{dir}")
}

fn remote_url(base: &str, dir: &str) -> String {
    format!("{}/clipboard.json", base_dir_url(base, dir))
}

fn image_url(base_dir: &str, file_name: &str) -> String {
    format!("{base_dir}/images/{file_name}")
}

/// 从绝对/相对路径取文件名（失败返回空串）。
fn file_name_of(path: &str) -> String {
    Path::new(path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_string()
}

/// 先写同目录临时文件再原子改名，避免断电/中断留下半截图片。
fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let parent = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(parent)?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("tmp");
    let tmp = parent.join(format!("{name}.tmp"));
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

fn http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())
}

/// 拉取远端条目并入本地；返回 (新增, 跳过)。远端尚无备份（404）视为空备份。
/// 远端图片在本地缺失时回补落盘，并把条目路径改写为本机路径。
async fn download_merge(
    state: &Arc<AppState>,
    base_dir: &str,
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
    // 解析失败上报错误，避免把损坏备份静默当成空备份而误判同步成功。
    let mut remote: Vec<ClipboardEntry> = serde_json::from_str(&body)
        .map_err(|e| format!("远端快照解析失败：{e}"))?;

    // 先在不持数据库锁的情况下回补远端图片（网络 IO），改写副本路径为本机路径。
    for e in remote.iter_mut() {
        if e.content_type == "image" {
            if let Err(err) =
                ensure_image_local(state, &client, base_dir, user, pass, e).await
            {
                let _ = err;
            }
        }
    }

    // 解析与回补完成后再加锁写库，避免连接句柄跨 await。
    let conn = state.db.lock().unwrap();
    let mut imported = 0usize;
    let mut skipped = 0usize;
    for e in remote {
        match db::merge_remote_entry(&conn, &e) {
            Ok(true) => imported += 1,
            Ok(false) => skipped += 1,
            Err(_) => skipped += 1,
        }
    }
    Ok((imported, skipped))
}

/// 回补单条远端图片：本地缺失则从 WebDAV images/ 拉回落盘，路径改写为本机路径。
/// 原图进 `images/`，缩略图进 `thumbs/`；拉取失败的缩略图置空，避免指向无效远端路径。
async fn ensure_image_local(
    state: &Arc<AppState>,
    client: &reqwest::Client,
    base_dir: &str,
    user: &str,
    pass: &str,
    entry: &mut ClipboardEntry,
) -> Result<(), String> {
    // 原图
    let content_file = file_name_of(&entry.content);
    if !content_file.is_empty() {
        let local_img = state.data_dir.join("images").join(&content_file);
        if !local_img.exists() {
            if let Ok(resp) = client
                .get(image_url(base_dir, &content_file))
                .basic_auth(user, Some(pass))
                .send()
                .await
            {
                if resp.status().is_success() {
                    if let Ok(bytes) = resp.bytes().await {
                        let _ = atomic_write(&local_img, &bytes);
                    }
                }
            }
        }
        if local_img.exists() {
            entry.content = local_img.to_string_lossy().into_owned();
        }
    }

    // 缩略图
    let thumb_file = entry
        .thumbnail
        .as_deref()
        .map(file_name_of)
        .unwrap_or_default();
    let mut local_thumb: Option<PathBuf> = None;
    if !thumb_file.is_empty() {
        let lt = state.data_dir.join("thumbs").join(&thumb_file);
        if !lt.exists() {
            if let Ok(resp) = client
                .get(image_url(base_dir, &thumb_file))
                .basic_auth(user, Some(pass))
                .send()
                .await
            {
                if resp.status().is_success() {
                    if let Ok(bytes) = resp.bytes().await {
                        let _ = atomic_write(&lt, &bytes);
                    }
                }
            }
        }
        if lt.exists() {
            local_thumb = Some(lt);
        }
    }
    entry.thumbnail = local_thumb.map(|p| p.to_string_lossy().into_owned());
    Ok(())
}

/// 上传快照：条目 JSON 覆盖 + 图片二进制随传。一次全表查询，条目列表复用。
/// 返回 (上传条目数, 上传图片文件数)。
async fn upload_snapshot(
    state: &Arc<AppState>,
    base_dir: &str,
    url: &str,
    user: &str,
    pass: &str,
) -> Result<(usize, usize), String> {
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

    // 确保远端 images/ 子目录存在：部分服务端不会随 PUT 自动建目录；MKCOL 失败忽略。
    let images_dir = format!("{base_dir}/images");
    let mkcol = reqwest::Method::from_bytes(b"MKCOL").map_err(|e| e.to_string())?;
    let _ = client
        .request(mkcol, images_dir)
        .basic_auth(user, Some(pass))
        .send()
        .await;

    let mut paths: Vec<PathBuf> = Vec::new();
    for e in &entries {
        if e.content_type != "image" {
            continue;
        }
        let c = PathBuf::from(&e.content);
        if c.exists() {
            paths.push(c);
        }
        if let Some(t) = &e.thumbnail {
            let tp = PathBuf::from(t);
            if tp.exists() {
                paths.push(tp);
            }
        }
    }

    let mut sent: HashSet<String> = HashSet::new();
    let mut images = 0usize;
    for p in paths {
        let file_name = match p.file_name().and_then(|n| n.to_str()) {
            Some(n) => n.to_string(),
            None => continue,
        };
        if !sent.insert(file_name.clone()) {
            continue;
        }
        let bytes = match std::fs::read(&p) {
            Ok(b) => b,
            Err(_) => continue,
        };
        let resp = client
            .put(image_url(base_dir, &file_name))
            .basic_auth(user, Some(pass))
            .header("Content-Type", "image/png")
            .body(bytes)
            .send()
            .await;
        if let Ok(resp) = resp {
            if resp.status().is_success() {
                images += 1;
            }
        }
    }
    Ok((count, images))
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
    let base_dir = base_dir_url(&settings.sync_webdav_url, &settings.sync_dir);
    let url = remote_url(&settings.sync_webdav_url, &settings.sync_dir);
    let user = settings.sync_username.clone();
    let pass = settings.sync_password.clone();

    let (imported, skipped) = download_merge(state, &base_dir, &url, &user, &pass).await?;
    let now = models::now_millis();
    let (uploaded, images) = if full_snapshot {
        upload_snapshot(state, &base_dir, &url, &user, &pass).await?
    } else {
        (0, 0)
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
        images,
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
