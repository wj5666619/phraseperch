//! 条目备份包导出 / 导入：以本地 JSON 文件作为跨设备交换介质，离线导出全部条目与图片原图，导入时合并去重。
//! 导出：全量条目元数据 + 图片原图（base64 内嵌）；导入：去重并入本地并回补图片资源。
//! file / video 本体不内嵌，仅保留元数据与远端引用（与现有跨端回补约束一致）。

use crate::crypto;
use crate::db;
use crate::models::{self, ClipboardEntry};
use crate::state::AppState;
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::State;

type AppStateState<'a> = State<'a, Arc<AppState>>;

const BACKUP_FORMAT: &str = "phraseperch-backup";
const BACKUP_VERSION: i32 = 1;

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BackupAsset {
    pub fingerprint: String,
    /// 图片原图 PNG 的 base64 编码
    #[serde(default)]
    pub data: String,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BackupPackage {
    pub format: String,
    pub version: i32,
    pub exported_at: i64,
    pub device_name: String,
    pub entries: Vec<ClipboardEntry>,
    pub assets: Vec<BackupAsset>,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct BackupResult {
    pub total: i64,
    pub imported: i64,
    pub skipped: i64,
    pub skipped_dup: i64,
    pub skipped_failed: i64,
}

/// 从图片绝对路径提取指纹（文件名 `<fp>.png` 中的 `<fp>`）。
fn fingerprint_from_path(content: &str) -> Option<String> {
    let name = Path::new(content).file_name()?.to_string_lossy().into_owned();
    name.strip_suffix(".png").map(|s| s.to_string())
}

/// 收集图片原图字节并编码为 base64，按指纹去重。
fn collect_image_assets(state: &AppState, entries: &[ClipboardEntry]) -> Vec<BackupAsset> {
    let images_dir = state.data_dir.join("images");
    let mut assets: Vec<BackupAsset> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();

    for e in entries.iter().filter(|e| e.content_type == "image") {
        let Some(fp) = fingerprint_from_path(&e.content) else {
            continue;
        };
        if !seen.insert(fp.clone()) {
            continue;
        }
        let img_path = images_dir.join(format!("{fp}.png"));
        let Ok(bytes) = std::fs::read(&img_path) else {
            continue;
        };
        assets.push(BackupAsset {
            fingerprint: fp,
            data: STANDARD.encode(&bytes),
        });
    }
    assets
}

/// 导出全量条目与图片原图到指定备份文件（JSON）。
#[tauri::command]
pub fn export_backup_to_file(state: AppStateState, path: String) -> Result<(), String> {
    let package = build_package(&state)?;
    write_package(&package, std::path::Path::new(&path))
}

/// 组装备份包：全量条目 + 图片原图（base64 内嵌），导出与自动备份共用。
fn build_package(state: &AppState) -> Result<BackupPackage, String> {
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
            100_000,
            0,
        )
        .map_err(|e| e.to_string())?
    };

    let assets = collect_image_assets(state, &entries);
    let device_name = state.settings.lock().unwrap().device_name.clone();

    Ok(BackupPackage {
        format: BACKUP_FORMAT.to_string(),
        version: BACKUP_VERSION,
        exported_at: models::now_millis(),
        device_name,
        entries,
        assets,
    })
}

fn write_package(package: &BackupPackage, path: &Path) -> Result<(), String> {
    let json = serde_json::to_string_pretty(package).map_err(|e| e.to_string())?;
    std::fs::write(path, json).map_err(|e| e.to_string())
}

/// 自动备份目录：设置里指定优先，留空则落在数据目录下的 backups。
fn backup_dir(state: &AppState) -> PathBuf {
    let custom = state.settings.lock().unwrap().auto_backup_dir.clone();
    let dir = if custom.trim().is_empty() {
        state.data_dir.join("backups")
    } else {
        PathBuf::from(custom.trim())
    };
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// 时间戳 → (年, 月, 日, 时, 分, 秒)，按 UTC 算。备份文件名要人能看懂，
/// 又不值得为这一处引入 chrono，这里用 days-from-civil 的标准逆算。
pub fn ymd_hms(ms: i64) -> (i64, u32, u32, u32, u32, u32) {
    let secs = ms.div_euclid(1000);
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as i64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    let year = if m <= 2 { y + 1 } else { y };
    (
        year,
        m,
        d,
        (rem / 3600) as u32,
        ((rem % 3600) / 60) as u32,
        (rem % 60) as u32,
    )
}

/// 写一份自动备份并轮转旧份，返回落盘文件名。
fn write_auto_backup(state: &AppState) -> Result<String, String> {
    let dir = backup_dir(state);
    let package = build_package(state)?;
    let (y, mo, d, h, mi, s) = ymd_hms(package.exported_at);
    let name = format!("phraseperch-backup-{y:04}{mo:02}{d:02}-{h:02}{mi:02}{s:02}.json");
    write_package(&package, &dir.join(&name))?;

    // 轮转：同名目录里只留最近 keep 份；keep 取 1..=60，防止设置写成 0 把新备份也删掉
    let keep = state.settings.lock().unwrap().auto_backup_keep.clamp(1, 60) as usize;
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.extension().and_then(|x| x.to_str()) == Some("json")
                        && p.file_name()
                            .and_then(|n| n.to_str())
                            .map(|n| n.starts_with("phraseperch-backup-"))
                            .unwrap_or(false)
                })
                .collect()
        })
        .unwrap_or_default();
    // 文件名里的时间戳定长，按名字排序即按时间排序（新的在后）
    files.sort();
    while files.len() > keep {
        let oldest = files.remove(0);
        let _ = std::fs::remove_file(oldest);
    }

    Ok(name)
}

/// 到点才备份：距上次备份不足间隔就跳过；返回 Some(文件名) 表示真写了。
pub fn run_scheduled_backup(state: &AppState) -> Result<Option<String>, String> {
    let (enabled, interval_hours, last_at) = {
        let s = state.settings.lock().unwrap();
        (s.auto_backup_enabled, s.auto_backup_interval_hours, s.auto_backup_last_at)
    };
    if !enabled {
        return Ok(None);
    }
    let interval_ms = interval_hours.clamp(1, 720) * 3_600_000;
    let now = models::now_millis();
    if last_at > 0 && now - last_at < interval_ms {
        return Ok(None);
    }
    let name = write_auto_backup(state)?;
    if let Ok(mut s) = state.settings.lock() {
        s.auto_backup_last_at = now;
        let _ = crate::settings::save(&state.data_dir, &s);
    }
    Ok(Some(name))
}

/// 后台巡检：每 15 分钟看一次是否到点，避免为定时器再引一个 cron 依赖。
pub fn spawn_auto_backup(state: Arc<AppState>) {
    std::thread::spawn(move || loop {
        if let Err(err) = run_scheduled_backup(&state) {
            eprintln!("[backup] 自动备份失败: {err}");
        }
        std::thread::sleep(std::time::Duration::from_secs(900));
    });
}

/// 设置页「立即备份一次」：不看间隔，直接写一份并返回文件名。
#[tauri::command]
pub fn auto_backup_run(state: AppStateState) -> Result<String, String> {
    let name = write_auto_backup(&state)?;
    if let Ok(mut s) = state.settings.lock() {
        s.auto_backup_last_at = models::now_millis();
        let _ = crate::settings::save(&state.data_dir, &s);
    }
    Ok(name)
}

/// 打开自动备份目录，方便用户自己挑一份恢复。
#[tauri::command]
pub fn auto_backup_open_dir(state: AppStateState) -> Result<(), String> {
    let dir = backup_dir(&state);
    std::process::Command::new("explorer")
        .arg(dir.as_os_str())
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// 回补图片原图到本机 images / thumbs 目录，返回该指纹对应的本机图片路径。
fn restore_image_asset(
    state: &AppState,
    asset: &BackupAsset,
) -> Option<String> {
    let images_dir = state.data_dir.join("images");
    let Ok(bytes) = STANDARD.decode(&asset.data) else {
        return None;
    };
    std::fs::create_dir_all(&images_dir).ok()?;
    let img_path = images_dir.join(format!("{}.png", asset.fingerprint));
    std::fs::write(&img_path, &bytes).ok()?;
    Some(img_path.to_string_lossy().into_owned())
}

/// 从备份文件并入条目：去重入库并回补图片资源，返回导入 / 重复 / 失败统计。
#[tauri::command]
pub fn import_backup_from_file(state: AppStateState, path: String) -> Result<BackupResult, String> {
    let raw = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let package: BackupPackage = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    if package.format != BACKUP_FORMAT {
        return Err("不是有效的 PhrasePerch 备份包".to_string());
    }

    // 回补图片资产，建立指纹 → 本机图片路径映射。
    let mut asset_map: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    for asset in &package.assets {
        if let Some(local_path) = restore_image_asset(&state, asset) {
            asset_map.insert(asset.fingerprint.clone(), local_path);
        }
    }

    let mut result = BackupResult {
        total: package.entries.len() as i64,
        ..Default::default()
    };

    let conn = state.db.lock().unwrap();
    let enc = crypto::entries_encryption_enabled();

    for mut e in package.entries {
        // 图片条目：把源机路径重写为本机回补路径。
        if e.content_type == "image" {
            if let Some(fp) = fingerprint_from_path(&e.content) {
                if let Some(local_path) = asset_map.get(&fp) {
                    e.content = local_path.clone();
                    let thumbs_dir = state.data_dir.join("thumbs");
                    let thumb_path = thumbs_dir.join(format!("{fp}.png"));
                    e.thumbnail = if thumb_path.exists() {
                        Some(thumb_path.to_string_lossy().into_owned())
                    } else {
                        None
                    };
                }
            }
        }

        // 加密开启时库内为密文，跳过失效的库内查重。
        let dup = !enc && db::exists(&conn, &e.content_type, &e.content).unwrap_or(false);
        if dup {
            result.skipped_dup += 1;
            result.skipped += 1;
            continue;
        }

        e.id = 0; // 由本地分配新 id
        match db::insert_entry(&conn, &e) {
            Ok(_) => result.imported += 1,
            Err(_) => {
                result.skipped_failed += 1;
                result.skipped += 1;
            }
        }
    }

    Ok(result)
}
