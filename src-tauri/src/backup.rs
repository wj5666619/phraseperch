//! 条目备份包导出 / 导入：以本地 JSON 文件作为跨设备交换介质，离线导出全部条目与图片原图，导入时合并去重。
//! 导出：全量条目元数据 + 图片原图（base64 内嵌）；导入：去重并入本地并回补图片资源。
//! file / video 本体不内嵌，仅保留元数据与远端引用（与现有跨端回补约束一致）。

use crate::crypto;
use crate::db;
use crate::models::{self, ClipboardEntry};
use crate::state::AppState;
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use std::path::Path;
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

    let assets = collect_image_assets(&state, &entries);
    let device_name = state.settings.lock().unwrap().device_name.clone();

    let package = BackupPackage {
        format: BACKUP_FORMAT.to_string(),
        version: BACKUP_VERSION,
        exported_at: models::now_millis(),
        device_name,
        entries,
        assets,
    };

    let json = serde_json::to_string_pretty(&package).map_err(|e| e.to_string())?;
    std::fs::write(&path, json).map_err(|e| e.to_string())?;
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
