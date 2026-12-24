use crate::db;
use crate::models::{self, ClipboardEntry, Settings};
use crate::state::AppState;
use crate::crypto;
use arboard::Clipboard;
use rusqlite::Connection;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::{Arc, MutexGuard};
use tauri::{Emitter, Manager, State};
use tauri_plugin_updater::UpdaterExt;

type AppStateState<'a> = State<'a, Arc<AppState>>;

fn lock_db(state: &Arc<AppState>) -> MutexGuard<'_, Connection> {
    state.db.lock().unwrap()
}

/// 按 id 查会话内存条目（未持久化条目 id 为负数）。
fn find_memory(state: &Arc<AppState>, id: i64) -> Option<ClipboardEntry> {
    state
        .memory_entries
        .lock()
        .unwrap()
        .iter()
        .find(|e| e.id == id)
        .cloned()
}

/// 内存条目是否命中列表过滤条件。
fn memory_match(
    e: &ClipboardEntry,
    search: Option<&str>,
    type_filter: Option<&str>,
    tag: Option<&str>,
    favorites_only: bool,
    source_app: Option<&str>,
    start_ts: Option<i64>,
    end_ts: Option<i64>,
) -> bool {
    if favorites_only && !e.is_favorite {
        return false;
    }
    if let Some(t) = type_filter.filter(|s| !s.is_empty()) {
        if e.content_type != t {
            return false;
        }
    }
    if let Some(q) = search.filter(|s| !s.trim().is_empty()) {
        if !e.content.contains(q) && !e.source_app.contains(q) && !e.tags.join(",").contains(q) {
            return false;
        }
    }
    if let Some(tg) = tag.filter(|s| !s.is_empty()) {
        if !e.tags.iter().any(|x| x == tg) {
            return false;
        }
    }
    if let Some(a) = source_app.filter(|s| !s.is_empty()) {
        if e.source_app != a {
            return false;
        }
    }
    if let Some(s) = start_ts {
        if e.timestamp < s {
            return false;
        }
    }
    if let Some(en) = end_ts {
        if e.timestamp >= en {
            return false;
        }
    }
    true
}

fn compare_entries(a: &ClipboardEntry, b: &ClipboardEntry, desc: bool) -> std::cmp::Ordering {
    let pinned = b.is_pinned.cmp(&a.is_pinned);
    if pinned != std::cmp::Ordering::Equal {
        return pinned;
    }
    let av = if a.is_pinned { a.pinned_order } else { a.sort_at };
    let bv = if b.is_pinned { b.pinned_order } else { b.sort_at };
    let ord = av.cmp(&bv);
    if desc {
        ord.reverse()
    } else {
        ord
    }
}

/// 填充瞬态字段 file_preview_exists：file 条目逐行检查路径是否至少一个存在；
/// image 条目检查落盘图片是否仍存在；其余类型恒为存在。同时解析来源 exe 图标缓存。
fn fill_existence(entry: &mut ClipboardEntry, data_dir: &std::path::Path) {
    match entry.content_type.as_str() {
        "file" | "video" => {
            entry.is_external = true;
            let first = entry
                .content
                .lines()
                .find(|p| !p.trim().is_empty())
                .map(|p| p.trim().to_string());
            entry.file_preview_exists = entry
                .content
                .lines()
                .any(|p| !p.trim().is_empty() && std::path::Path::new(p.trim()).exists());
            entry.file_icon = first
                .as_deref()
                .and_then(|p| crate::app_icon::resolve_file_icon(p, data_dir));
        }
        "image" => {
            entry.file_preview_exists = std::path::Path::new(&entry.content).exists();
        }
        _ => entry.file_preview_exists = true,
    }
    entry.app_icon =
        crate::app_icon::resolve_app_icon(entry.source_app_path.as_deref(), data_dir);
}

#[tauri::command]
pub fn list_entries(
    state: AppStateState,
    search: Option<String>,
    type_filter: Option<String>,
    tag: Option<String>,
    favorites_only: Option<bool>,
    source_app: Option<String>,
    start_ts: Option<i64>,
    end_ts: Option<i64>,
    sort_desc: Option<bool>,
    limit: Option<i64>,
    offset: Option<i64>,
) -> Result<Vec<ClipboardEntry>, String> {
    let want = limit.unwrap_or(200) as usize;
    let offset = offset.unwrap_or(0) as usize;
    let fav = favorites_only.unwrap_or(false);
    let sort_desc = sort_desc.unwrap_or(true);

    // 会话内存条目（持久化关闭时不落盘）数量，作为 DB 查询缓冲，避免全量物化。
    let mem_count = state.memory_entries.lock().unwrap().len();
    let db_limit = (want + mem_count) as i64;

    let conn = lock_db(&state);
    let mut out = db::list_entries(
        &conn,
        search.as_deref(),
        type_filter.as_deref(),
        tag.as_deref(),
        fav,
        source_app.as_deref(),
        start_ts,
        end_ts,
        sort_desc,
        db_limit,
        0,
    )
    .map_err(|e| e.to_string())?;

    // 叠加会话内存条目
    {
        let mem = state.memory_entries.lock().unwrap();
        for e in mem.iter() {
            if memory_match(
                e,
                search.as_deref(),
                type_filter.as_deref(),
                tag.as_deref(),
                fav,
                source_app.as_deref(),
                start_ts,
                end_ts,
            ) {
                out.push(e.clone());
            }
        }
    }

    out.sort_by(|a, b| compare_entries(a, b, sort_desc));
    out = out.into_iter().skip(offset).take(want).collect();

    out.iter_mut().for_each(|e| {
        fill_existence(e, &state.data_dir);
        // 列表项不回传富文本 HTML 快照：该长字符串仅在详情/复制时按 id 取全量，
        // 避免数百条历史把 HTML 快照常驻前端内存。
        e.html_content = None;
    });
    Ok(out)
}

/// 读取图片条目识别出的文字（OCR）。列表不携带这串文本，详情按需取一次，
/// 这样即使 OCR 很有料也不会把几百条历史撑大。
#[tauri::command]
pub fn entry_ocr_text(state: AppStateState, id: i64) -> Result<String, String> {
    if id < 0 {
        return Ok(String::new());
    }
    let conn = lock_db(&state);
    db::ocr_text_of(&conn, id).map_err(|e| e.to_string())
}

/// 读取条目的自动过期时间（毫秒时间戳）；未登记（非敏感条目/未开自动过期）返回 None。
#[tauri::command]
pub fn entry_ttl(state: AppStateState, id: i64) -> Result<Option<i64>, String> {
    if id < 0 {
        return Ok(None);
    }
    let conn = lock_db(&state);
    db::ttl_of(&conn, id).map_err(|e| e.to_string())
}

/// 递归统计目录占用（数据库、图片缓存、文件回补副本都在数据目录下）。
fn dir_usage(path: &std::path::Path) -> u64 {
    let Ok(rd) = std::fs::read_dir(path) else {
        return 0;
    };
    let mut total = 0u64;
    for e in rd.flatten() {
        let Ok(meta) = e.metadata() else { continue };
        if meta.is_dir() {
            total += dir_usage(&e.path());
        } else {
            total += meta.len();
        }
    }
    total
}

/// 洞察面板数据：一次性返回总量、增量、使用次数、类型分布、来源排行、
/// 高频条目与近 14 天新增曲线。`tz_offset_min` 传前端 `Date.getTimezoneOffset()`
/// （UTC 减本地，分钟），用于把时间戳折成本地日再分桶。
#[tauri::command]
pub fn stats_overview(state: AppStateState, tz_offset_min: Option<i32>) -> Result<db::StatsOverview, String> {
    let now = models::now_millis();
    let mut stats = {
        let conn = lock_db(&state);
        db::stats_overview(&conn, now, tz_offset_min.unwrap_or(0) as i64)
            .map_err(|e| e.to_string())?
    };
    // 存储占用：数据目录整体体积（含旁路缓存），给「值不值得留」一个直观尺度。
    let usage = dir_usage(&state.data_dir);
    stats.storage_bytes = usage;
    Ok(stats)
}

#[tauri::command]
pub fn get_entry(state: AppStateState, id: i64) -> Result<Option<ClipboardEntry>, String> {
    if let Some(m) = find_memory(state.inner(), id) {
        return Ok(Some(m));
    }
    let conn = lock_db(&state);
    let mut entry = db::get_entry(&conn, id).map_err(|e| e.to_string())?;
    if let Some(e) = entry.as_mut() {
        fill_existence(e, &state.data_dir);
    }
    Ok(entry)
}

/// 移除单条记录：会话内存 / 数据库 + 图片缩略图回收 + 外部监听与贴纸几何清理。
/// 回收条目关联的磁盘副本：image 原图/缩略图、file/video 的 files/ 回补副本；
/// 同路径被多条目共享时引用归零才删，外部原始路径不动。
fn reclaim_entry_files(state: &Arc<AppState>, entry: &ClipboardEntry) {
    let files_root = state.data_dir.join("files");
    if entry.content_type == "image" {
        let conn = lock_db(state);
        if db::count_image_refs(&conn, &entry.content).unwrap_or(1) == 0 {
            let _ = std::fs::remove_file(&entry.content);
        }
        if let Some(thumb) = &entry.thumbnail {
            if db::count_image_refs(&conn, thumb).unwrap_or(1) == 0 {
                let _ = std::fs::remove_file(thumb);
            }
        }
    } else if entry.content_type == "file" || entry.content_type == "video" {
        let conn = lock_db(state);
        for raw in entry.content.lines() {
            let raw = raw.trim();
            let p = PathBuf::from(raw);
            if p.starts_with(&files_root) && db::count_image_refs(&conn, raw).unwrap_or(1) == 0 {
                let _ = std::fs::remove_file(&p);
            }
        }
    }
}

fn remove_one(state: &Arc<AppState>, id: i64) -> Result<(), String> {
    if find_memory(state, id).is_some() {
        let mut mem = state.memory_entries.lock().unwrap();
        if let Some(idx) = mem.iter().position(|e| e.id == id) {
            let e = mem.remove(idx);
            if e.content_type == "image" {
                let _ = std::fs::remove_file(&e.content);
                if let Some(thumb) = e.thumbnail {
                    let _ = std::fs::remove_file(thumb);
                }
            } else if e.content_type == "file" || e.content_type == "video" {
                // 会话内存条目未持久化、无共享引用，直接回收 files/ 下回补副本；外部原始路径不动。
                let files_root = state.data_dir.join("files");
                for raw in e.content.lines() {
                    let p = PathBuf::from(raw.trim());
                    if p.starts_with(&files_root) {
                        let _ = std::fs::remove_file(&p);
                    }
                }
            }
        }
        drop(mem);
        crate::external::cancel_watch(state, id);
        crate::sticker::prune_geometry(&state.data_dir, id);
        return Ok(());
    }
    let entry = {
        let conn = lock_db(state);
        db::get_entry(&conn, id).map_err(|e| e.to_string())?
    };
    {
        let conn = lock_db(state);
        db::delete_entry(&conn, id).map_err(|e| e.to_string())?;
    }
    // 回收图片文件：同指纹图片可能被多条目共享，引用归零才删，避免误删仍被使用的图。
    if let Some(e) = entry {
        if e.content_type == "image" {
            let conn = lock_db(state);
            if db::count_image_refs(&conn, &e.content).unwrap_or(1) == 0 {
                let _ = std::fs::remove_file(&e.content);
            }
            if let Some(thumb) = e.thumbnail.clone() {
                if db::count_image_refs(&conn, &thumb).unwrap_or(1) == 0 {
                    let _ = std::fs::remove_file(thumb);
                }
            }
        } else if e.content_type == "file" || e.content_type == "video" {
            // 回收 files/ 下回补副本：同路径可能被多条目共享，引用归零才删；外部原始路径不动。
            let files_root = state.data_dir.join("files");
            let conn = lock_db(state);
            for raw in e.content.lines() {
                let raw = raw.trim();
                let p = PathBuf::from(raw);
                if p.starts_with(&files_root)
                    && db::count_image_refs(&conn, raw).unwrap_or(1) == 0
                {
                    let _ = std::fs::remove_file(&p);
                }
            }
        }
    }
    crate::external::cancel_watch(state, id);
    crate::sticker::prune_geometry(&state.data_dir, id);
    Ok(())
}

#[tauri::command]
pub fn delete_entry(app: tauri::AppHandle, state: AppStateState, id: i64) -> Result<(), String> {
    remove_one(state.inner(), id)?;
    let _ = app.emit("entry-removed", id);
    Ok(())
}

#[tauri::command]
pub fn delete_entries(app: tauri::AppHandle, state: AppStateState, ids: Vec<i64>) -> Result<usize, String> {
    let mut removed = 0usize;
    for id in ids {
        remove_one(state.inner(), id)?;
        let _ = app.emit("entry-removed", id);
        removed += 1;
    }
    Ok(removed)
}

#[tauri::command]
pub fn clear_history(app: tauri::AppHandle, state: AppStateState, keep_pinned: Option<bool>) -> Result<(), String> {
    let keep_pinned = keep_pinned.unwrap_or(true);
    // 先收集待删图片与 files/ 回补副本，避免批量清理后文件残留
    let images = {
        let conn = lock_db(&state);
        let files_root = state.data_dir.join("files");
        db::list_entries(&conn, None, None, None, false, None, None, None, true, 100_000, 0)
            .map_err(|e| e.to_string())?
            .into_iter()
            .filter(|e| {
                e.content_type == "image" || e.content_type == "file" || e.content_type == "video"
            })
            .filter(|e| !keep_pinned || !e.is_pinned)
            .flat_map(|e| {
                let mut paths: Vec<String> = Vec::new();
                if e.content_type == "image" {
                    paths.push(e.content.clone());
                    if let Some(thumb) = e.thumbnail {
                        paths.push(thumb);
                    }
                } else {
                    for raw in e.content.lines() {
                        let p = PathBuf::from(raw.trim());
                        if p.starts_with(&files_root) {
                            paths.push(raw.trim().to_string());
                        }
                    }
                }
                paths
            })
            .collect::<Vec<_>>()
    };
    {
        let conn = lock_db(&state);
        db::clear_history(&conn, keep_pinned).map_err(|e| e.to_string())?;
    }
    // 会话内存条目同步清理（保留置顶）
    {
        let mut mem = state.memory_entries.lock().unwrap();
        let mut kept = Vec::new();
        for e in mem.drain(..) {
            if keep_pinned && e.is_pinned {
                kept.push(e);
            } else if e.content_type == "image" {
                let _ = std::fs::remove_file(&e.content);
                if let Some(thumb) = e.thumbnail {
                    let _ = std::fs::remove_file(thumb);
                }
            } else if e.content_type == "file" || e.content_type == "video" {
                let files_root = state.data_dir.join("files");
                for raw in e.content.lines() {
                    let p = PathBuf::from(raw.trim());
                    if p.starts_with(&files_root) {
                        let _ = std::fs::remove_file(&p);
                    }
                }
            }
        }
        *mem = kept;
    }
    for path in images {
        // 库已清空，仅删无存活引用的图；置顶条目仍共享的图予以保留。
        let conn = lock_db(&state);
        if db::count_image_refs(&conn, &path).unwrap_or(1) == 0 {
            let _ = std::fs::remove_file(path);
        }
    }
    // 贴纸几何为临时缓存，随历史清空一并删除
    crate::sticker::clear_geometries(&state.data_dir);
    let _ = app.emit("history-cleared", ());
    Ok(())
}

/// 全历史重复合并：按内容类型+正文分组，合并重复条目到代表条目（保留固定/收藏/标签/备注），
/// 代表条目移到顶部，删除其余重复条目。返回 (合并组数, 删除条数)。
#[tauri::command]
pub fn merge_duplicates(state: AppStateState) -> Result<(usize, usize), String> {
    let entries = {
        let conn = lock_db(&state);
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

    let mut groups: std::collections::HashMap<(String, String), Vec<ClipboardEntry>> =
        std::collections::HashMap::new();
    for e in &entries {
        groups
            .entry((e.content_type.clone(), e.content.clone()))
            .or_default()
            .push(e.clone());
    }

    let mut merged = 0usize;
    let mut removed = 0usize;
    let now = models::now_millis();

    for mut group in groups.into_values() {
        if group.len() < 2 {
            continue;
        }
        // 代表条目优先：置顶 > 收藏 > id 最小（最早创建）
        group.sort_by(|a, b| {
            b.is_pinned
                .cmp(&a.is_pinned)
                .then(b.is_favorite.cmp(&a.is_favorite))
                .then(a.id.cmp(&b.id))
        });
        let survivor = group.remove(0);

        let mut tags = survivor.tags.clone();
        let mut note = survivor.note.clone();
        for dup in &group {
            for t in &dup.tags {
                if !tags.contains(t) {
                    tags.push(t.clone());
                }
            }
            if note.trim().is_empty() && !dup.note.trim().is_empty() {
                note = dup.note.clone();
            }
        }

        {
            let conn = lock_db(&state);
            let _ = db::update_tags(&conn, survivor.id, &tags);
            let _ = db::update_note(&conn, survivor.id, &note);
            let _ = db::mark_used(&conn, survivor.id, true, now);
        }

        for dup in group {
            // 图片指纹复用时 survivor 与 dup 共享同一落盘文件，仅在路径不同时回收
            if dup.content_type == "image" && dup.content != survivor.content {
                let _ = std::fs::remove_file(&dup.content);
                if let Some(thumb) = &dup.thumbnail {
                    let _ = std::fs::remove_file(thumb);
                }
            }
            {
                let conn = lock_db(&state);
                db::delete_entry(&conn, dup.id).map_err(|e| e.to_string())?;
            }
            removed += 1;
        }
        merged += 1;
    }
    Ok((merged, removed))
}

#[tauri::command]
pub fn toggle_pin(state: AppStateState, id: i64) -> Result<bool, String> {
    {
        let mut mem = state.memory_entries.lock().unwrap();
        if let Some(e) = mem.iter_mut().find(|x| x.id == id) {
            e.is_pinned = !e.is_pinned;
            return Ok(e.is_pinned);
        }
    }
    let conn = lock_db(&state);
    db::toggle_pin(&conn, id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn toggle_favorite(state: AppStateState, id: i64) -> Result<bool, String> {
    {
        let mut mem = state.memory_entries.lock().unwrap();
        if let Some(e) = mem.iter_mut().find(|x| x.id == id) {
            e.is_favorite = !e.is_favorite;
            return Ok(e.is_favorite);
        }
    }
    let conn = lock_db(&state);
    db::toggle_favorite(&conn, id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn update_pinned_order(
    state: AppStateState,
    orders: Vec<(i64, i64)>,
) -> Result<(), String> {
    let conn = lock_db(&state);
    db::update_pinned_order(&conn, &orders).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn update_tags(state: AppStateState, id: i64, tags: Vec<String>) -> Result<(), String> {
    {
        let mut mem = state.memory_entries.lock().unwrap();
        if let Some(e) = mem.iter_mut().find(|x| x.id == id) {
            e.tags = tags;
            return Ok(());
        }
    }
    let conn = lock_db(&state);
    db::update_tags(&conn, id, &tags).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn update_note(state: AppStateState, id: i64, note: String) -> Result<(), String> {
    {
        let mut mem = state.memory_entries.lock().unwrap();
        if let Some(e) = mem.iter_mut().find(|x| x.id == id) {
            e.note = note;
            return Ok(());
        }
    }
    let conn = lock_db(&state);
    db::update_note(&conn, id, &note).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn remove_tag(state: AppStateState, tag: String) -> Result<(), String> {
    let conn = lock_db(&state);
    let mut stmt = conn
        .prepare("SELECT id, tags FROM entries")
        .map_err(|e| e.to_string())?;
    let rows: Vec<(i64, String)> = stmt
        .query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)))
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    for (id, tags_json) in rows {
        let tags: Vec<String> = serde_json::from_str(&tags_json).unwrap_or_default();
        let next: Vec<String> = tags.into_iter().filter(|t| t != &tag).collect();
        db::update_tags(&conn, id, &next).map_err(|e| e.to_string())?;
    }
    // 同步移除独立标签表与配色覆盖（先写回内存，再落盘）
    {
        let mut settings = state.settings.lock().unwrap();
        settings.tag_names.retain(|t| t != &tag);
        settings.tag_colors.remove(&tag.to_lowercase());
        let disk = settings.clone();
        crate::settings::save(&state.data_dir, &disk)?;
    }
    Ok(())
}

#[tauri::command]
pub fn list_tags(state: AppStateState) -> Result<Vec<String>, String> {
    let conn = lock_db(&state);
    let mut stmt = conn
        .prepare("SELECT tags FROM entries")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|e| e.to_string())?;
    let mut set: Vec<String> = Vec::new();
    for r in rows {
        let tags_json = r.map_err(|e| e.to_string())?;
        let tags: Vec<String> = serde_json::from_str(&tags_json).unwrap_or_default();
        for t in tags {
            if !set.contains(&t) {
                set.push(t);
            }
        }
    }
    for e in state.memory_entries.lock().unwrap().iter() {
        for t in &e.tags {
            if !set.contains(t) {
                set.push(t.clone());
            }
        }
    }
    // 并入独立标签名表（未挂载到条目的标签）
    for t in state.settings.lock().unwrap().tag_names.iter() {
        if !set.contains(t) {
            set.push(t.clone());
        }
    }
    Ok(set)
}

/// 新建独立标签（未挂载条目也可存在）；重名忽略。
#[tauri::command]
pub fn add_tag(state: AppStateState, name: String) -> Result<(), String> {
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err("标签名不能为空".to_string());
    }
    {
        let mut settings = state.settings.lock().unwrap();
        if !settings.tag_names.contains(&name) {
            settings.tag_names.push(name);
        }
        let disk = settings.clone();
        crate::settings::save(&state.data_dir, &disk)?;
    }
    Ok(())
}

/// 全局重命名标签：所有条目里的旧标签替换为新标签，合并重复，并迁移标签配色覆盖。
#[tauri::command]
pub fn rename_tag(
    state: AppStateState,
    old: String,
    new: String,
) -> Result<(), String> {
    let old = old.trim().to_string();
    let new = new.trim().to_string();
    if old.is_empty() || new.is_empty() {
        return Err("标签名不能为空".to_string());
    }

    // 会话内存条目同步替换
    {
        let mut mem = state.memory_entries.lock().unwrap();
        for e in mem.iter_mut() {
            if let Some(pos) = e.tags.iter().position(|t| t == &old) {
                e.tags.remove(pos);
                if !e.tags.contains(&new) {
                    e.tags.push(new.clone());
                }
            }
        }
    }

    let conn = lock_db(&state);
    db::rename_tag(&conn, &old, &new).map_err(|e| e.to_string())?;

    // 迁移标签配色覆盖与独立标签表：旧 → 新（不覆盖新键已有配色）；先写回内存再落盘
    {
        let mut settings = state.settings.lock().unwrap();
        let old_key = old.to_lowercase();
        let new_key = new.to_lowercase();
        if let Some(color) = settings.tag_colors.remove(&old_key) {
            settings.tag_colors.entry(new_key).or_insert(color);
        }
        settings.tag_names = settings
            .tag_names
            .iter()
            .map(|t| if t == &old { new.clone() } else { t.clone() })
            .fold(Vec::<String>::new(), |mut acc, t| {
                if !acc.contains(&t) {
                    acc.push(t);
                }
                acc
            });
        let disk = settings.clone();
        crate::settings::save(&state.data_dir, &disk)?;
    }
    Ok(())
}

/// 截断为预览长度（按字符，换行折叠为空格）。
fn preview_text(text: &str, max: usize) -> String {
    let flat: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= max {
        flat
    } else {
        flat.chars().take(max).collect::<String>()
    }
}

/// 详情页编辑条目正文（仅文本/链接/代码等文本条目），回写内容与预览。
#[tauri::command]
pub fn update_content(
    state: AppStateState,
    id: i64,
    content: String,
) -> Result<(), String> {
    let trimmed = content.trim().to_string();
    if trimmed.is_empty() {
        return Err("内容不能为空".to_string());
    }
    let preview = preview_text(&trimmed, 120);

    {
        let mut mem = state.memory_entries.lock().unwrap();
        if let Some(e) = mem.iter_mut().find(|x| x.id == id) {
            e.content = trimmed;
            e.preview = preview;
            return Ok(());
        }
    }
    let conn = lock_db(&state);
    db::update_content(&conn, id, &trimmed, &preview).map_err(|e| e.to_string())
}

/// 手动新增一条文本剪贴板记录，复用采集落库 / 去重 / 事件广播链路。
#[tauri::command]
pub fn add_manual_entry(
    app: tauri::AppHandle,
    state: AppStateState,
    text: String,
) -> Result<(), String> {
    let trimmed = text.trim().to_string();
    if trimmed.is_empty() {
        return Err("内容不能为空".to_string());
    }
    let settings = state.settings.lock().unwrap().clone();
    let now = models::now_millis();
    let preview = preview_text(&trimmed, 120);
    let entry = ClipboardEntry {
        id: 0,
        content_type: "text".to_string(),
        content: trimmed,
        html_content: None,
        source_app: "手动".to_string(),
        source_app_path: None,
        thumbnail: None,
        timestamp: now,
        created_at: now,
        last_used_at: 0,
        sort_at: now,
        preview,
        is_pinned: false,
        is_favorite: false,
        is_external: false,
        pinned_order: 0,
        file_preview_exists: true,
        app_icon: None,
        file_icon: None,
        tags: vec![],
        note: String::new(),
        use_count: 0,
        device_id: settings.device_id.clone(),
        device_name: settings.device_name.clone(),
        file_refs: Vec::new(),
        ocr_text: String::new(),
    };
    crate::collector::push_entry(&app, &state.inner().clone(), entry, false);
    Ok(())
}

/// 批量另存：把选中图片原图复制到目录；file/video 条目把首个/全部文件复制到目录。
#[tauri::command]
pub fn save_entries_batch(
    state: AppStateState,
    ids: Vec<i64>,
    dir: String,
) -> Result<usize, String> {
    let out_dir = std::path::PathBuf::from(&dir);
    std::fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
    let mut saved = 0usize;

    for id in ids {
        let entry = match find_memory(state.inner(), id) {
            Some(m) => m,
            None => {
                let conn = lock_db(&state);
                match db::get_entry(&conn, id).map_err(|e| e.to_string())? {
                    Some(e) => e,
                    None => continue,
                }
            }
        };
        match entry.content_type.as_str() {
            "image" => {
                let src = std::path::PathBuf::from(&entry.content);
                if !src.is_file() {
                    continue;
                }
                let ext = src
                    .extension()
                    .and_then(|x| x.to_str())
                    .unwrap_or("png");
                let dest = out_dir.join(format!("clipboard-{id}.{ext}"));
                std::fs::copy(&src, &dest).map_err(|e| e.to_string())?;
                saved += 1;
            }
            "file" | "video" => {
                for line in entry.content.lines() {
                    let p = line.trim();
                    if p.is_empty() {
                        continue;
                    }
                    let src = std::path::PathBuf::from(p);
                    if !src.is_file() {
                        continue;
                    }
                    let name = src
                        .file_name()
                        .and_then(|x| x.to_str())
                        .unwrap_or("file")
                        .to_string();
                    let dest = out_dir.join(name);
                    std::fs::copy(&src, &dest).map_err(|e| e.to_string())?;
                    saved += 1;
                }
            }
            _ => continue,
        }
    }
    Ok(saved)
}

/// 在资源管理器中定位条目关联的文件（选中首个文件）。
#[tauri::command]
pub fn reveal_file(state: AppStateState, id: i64) -> Result<(), String> {
    let entry = match find_memory(state.inner(), id) {
        Some(m) => m,
        None => {
            let conn = lock_db(&state);
            db::get_entry(&conn, id)
                .map_err(|e| e.to_string())?
                .ok_or("条目不存在")?
        }
    };
    let first = entry
        .content
        .lines()
        .find(|p| !p.trim().is_empty())
        .unwrap_or("");
    let path = std::path::PathBuf::from(first.trim());
    if !path.exists() {
        return Err("文件不存在".to_string());
    }
    #[cfg(windows)]
    {
        std::process::Command::new("explorer")
            .arg("/select,")
            .arg(path)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(not(windows))]
    {
        let _ = path;
    }
    Ok(())
}

/// 持久化设置并同步副作用（开机自启、托盘显隐、热键重注册）。
fn persist_settings(
    app: &tauri::AppHandle,
    state: &AppStateState,
    settings: Settings,
) -> Result<(), String> {
    let mut settings = settings;
    settings.normalize();
    let old = state.settings.lock().unwrap().clone();
    // 落盘副本：启用凭据加密且已解锁时，把明文凭据加密为密文再写盘，内存保留明文。
    let mut disk = settings.clone();
    let key = state.secret.lock().unwrap();
    let key_copy = *key;
    if settings.enc_enabled && key_copy.is_some() {
        crypto::seal_secrets(&mut disk, key_copy.as_ref().unwrap());
    }
    drop(key);
    crate::settings::save(&state.data_dir, &disk)?;
    *state.settings.lock().unwrap() = settings.clone();
    // 同步条目加密运行时槽（密钥沿用凭据口令派生密钥，未解锁则保持明文容错）。
    crypto::sync_runtime(key_copy, settings.encrypt_enabled);

    // 条目加密开关切换：批量迁移库内条目内容；密钥未载入时不迁移，保持现状容错。
    if old.encrypt_enabled != settings.encrypt_enabled && key_copy.is_some() {
        let conn = state.db.lock().unwrap();
        let _ = db::migrate_entries(&conn, settings.encrypt_enabled);
    }
    // 同步开机自启注册表项
    let _ = crate::autostart::set_autostart(settings.autostart);
    // 托盘图标显隐
    crate::tray::apply_tray_visibility(app, settings.hide_tray_icon);
    // 热键可能变更，重新注册全局快捷键
    crate::hotkey::register_all(app);
    Ok(())
}

#[tauri::command]
pub fn get_settings(state: AppStateState) -> Result<Settings, String> {
    Ok(state.settings.lock().unwrap().clone())
}

#[tauri::command]
pub fn save_settings(
    app: tauri::AppHandle,
    state: AppStateState,
    settings: Settings,
) -> Result<(), String> {
    persist_settings(&app, &state, settings)
}

/// 导出当前设置为 JSON 文本（供复制/存文件，后续可用于二维码分享）。
#[tauri::command]
pub fn export_settings(state: AppStateState) -> Result<String, String> {
    let s = state.settings.lock().unwrap().clone();
    serde_json::to_string_pretty(&s).map_err(|e| e.to_string())
}

/// 把当前设置 JSON 写入用户指定的备份文件。
#[tauri::command]
pub fn export_settings_to_file(state: AppStateState, path: String) -> Result<(), String> {
    let s = state.settings.lock().unwrap().clone();
    let json = serde_json::to_string_pretty(&s).map_err(|e| e.to_string())?;
    std::fs::write(&path, json).map_err(|e| e.to_string())
}

/// 从 JSON 文本导入设置并落库；解析失败返回错误，不覆盖现有配置。
#[tauri::command]
pub fn import_settings(
    app: tauri::AppHandle,
    state: AppStateState,
    payload: String,
) -> Result<Settings, String> {
    let parsed: Settings = serde_json::from_str(&payload).map_err(|e| e.to_string())?;
    let mut settings = parsed;
    settings.normalize();
    persist_settings(&app, &state, settings.clone())?;
    Ok(settings)
}

/// 从备份文件读取 JSON 并导入设置。
#[tauri::command]
pub fn import_settings_from_file(
    app: tauri::AppHandle,
    state: AppStateState,
    path: String,
) -> Result<Settings, String> {
    let raw = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    import_settings(app, state, raw)
}

// ── A1 外部纯文本文件预览 ──

/// 可安全读取为只读预览的文本扩展名白名单。
const TEXT_PREVIEW_EXTS: [&str; 13] = [
    "txt", "md", "markdown", "json", "log", "csv", "ini", "conf", "yml", "yaml", "xml",
    "toml", "env",
];
/// 单次读取的字节上限，避免大文件撑爆内存。
const TEXT_PREVIEW_MAX_BYTES: u64 = 512 * 1024;
/// 预览展示的字符上限，超出截断。
const TEXT_PREVIEW_MAX_CHARS: usize = 20_000;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextFilePreview {
    pub name: String,
    pub content: String,
    pub truncated: bool,
    pub size: i64,
}

/// 读取外部纯文本文件前若干内容用于预览；非文本/非 UTF-8 给出明确错误。
#[tauri::command]
pub fn read_text_file_preview(path: String) -> Result<TextFilePreview, String> {
    use std::io::Read;

    let p = PathBuf::from(&path);
    let meta = std::fs::metadata(&p).map_err(|e| format!("文件不可读：{e}"))?;
    if !meta.is_file() {
        return Err("所选路径不是文件".to_string());
    }
    let ext = p
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    if !TEXT_PREVIEW_EXTS.contains(&ext.as_str()) {
        return Err("该文件类型不支持文本预览".to_string());
    }

    let size = meta.len() as i64;
    let take_len = std::cmp::min(meta.len(), TEXT_PREVIEW_MAX_BYTES);
    let mut reader = std::fs::File::open(&p).map_err(|e| format!("打开失败：{e}"))?;
    let mut buf = Vec::with_capacity(take_len as usize);
    reader
        .by_ref()
        .take(take_len)
        .read_to_end(&mut buf)
        .map_err(|e| format!("读取失败：{e}"))?;
    let text = String::from_utf8(buf).map_err(|_| "文件非 UTF-8 文本，无法预览".to_string())?;

    let truncated = text.chars().count() > TEXT_PREVIEW_MAX_CHARS;
    let content: String = text.chars().take(TEXT_PREVIEW_MAX_CHARS).collect();
    let name = p
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_string();
    Ok(TextFilePreview {
        name,
        content,
        truncated,
        size,
    })
}

// ── A2 打开本机数据目录 ──

#[tauri::command]
pub fn open_data_folder(app: tauri::AppHandle, state: AppStateState) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    app.opener()
        .open_path(state.data_dir.to_string_lossy().as_ref(), None::<&str>)
        .map_err(|e| format!("打开数据目录失败：{e}"))
}

// ── A3 恢复默认设置 ──

/// 恢复默认设置；保留本机设备标识与凭据加密配置，避免重置后被识别为新设备或锁死已加密条目。
#[tauri::command]
pub fn reset_settings(
    app: tauri::AppHandle,
    state: AppStateState,
) -> Result<Settings, String> {
    let current = state.settings.lock().unwrap().clone();
    let mut reset = Settings::default();
    reset.device_id = current.device_id.clone();
    reset.device_name = current.device_name.clone();
    reset.enc_enabled = current.enc_enabled;
    reset.enc_salt = current.enc_salt.clone();
    reset.enc_verifier = current.enc_verifier.clone();
    persist_settings(&app, &state, reset.clone())?;
    Ok(reset)
}

/// 手动清理孤儿图片/缩略图缓存，返回本次删除的文件数。
#[tauri::command]
pub fn cleanup_image_cache(state: AppStateState) -> Result<usize, String> {
    let conn = lock_db(state.inner());
    let (_, removed) =
        db::prune_image_cache(&conn, &state.data_dir).map_err(|e| e.to_string())?;
    Ok(removed)
}

#[tauri::command]
pub fn copy_text(text: String) -> Result<(), String> {
    let mut clipboard = Clipboard::new().map_err(|e| e.to_string())?;
    clipboard.set_text(text).map_err(|e| e.to_string())?;
    Ok(())
}

/// 隐藏主窗口（复制/粘贴后收起面板；钉住面板开启时不调用）。
#[tauri::command]
pub fn hide_main_window(app: tauri::AppHandle) -> Result<(), String> {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
    }
    Ok(())
}

/// 主窗口置顶切换（始终在前），返回切换后的置顶状态。
#[tauri::command]
pub fn set_window_pinned(app: tauri::AppHandle, pinned: bool) -> Result<(), String> {
    if let Some(w) = app.get_webview_window("main") {
        w.set_always_on_top(pinned).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// 读取主窗口当前是否置顶。
#[tauri::command]
pub fn get_window_pinned(app: tauri::AppHandle) -> Result<bool, String> {
    Ok(app
        .get_webview_window("main")
        .and_then(|w| w.is_always_on_top().ok())
        .unwrap_or(false))
}

/// 图片条目另存到目标路径：文件图片直接复制原文件保留原格式；采集图片复制落盘 PNG。
#[tauri::command]
pub fn save_entry_image(state: AppStateState, id: i64, target: String) -> Result<(), String> {
    let entry = match find_memory(state.inner(), id) {
        Some(m) => m,
        None => {
            let conn = lock_db(&state);
            db::get_entry(&conn, id).map_err(|e| e.to_string())?.ok_or("条目不存在")?
        }
    };
    if entry.content_type != "image" {
        return Err("不是图片条目".to_string());
    }
    let src = std::path::PathBuf::from(&entry.content);
    if !src.is_file() {
        return Err("源图片不存在".to_string());
    }
    std::fs::copy(&src, &target).map_err(|e| e.to_string())?;
    Ok(())
}

/// 把指定条目写入系统剪贴板（plain=true 仅写纯文本），并标记已用。
fn write_entry_to_clipboard(
    state: &Arc<AppState>,
    id: i64,
    plain: bool,
) -> Result<ClipboardEntry, String> {
    let entry = match find_memory(state, id) {
        Some(m) => m,
        None => {
            let conn = lock_db(state);
            db::get_entry(&conn, id).map_err(|e| e.to_string())?.ok_or("条目不存在")?
        }
    };

    // 本次写入是本程序自己造成的，先抑制一轮采集，避免同一份内容被再记一条。
    crate::collector::suppress_for(2500);
    let mut clipboard = Clipboard::new().map_err(|e| e.to_string())?;
    match entry.content_type.as_str() {
        "image" => {
            let img = image::open(&entry.content).map_err(|e| e.to_string())?;
            let (w, h) = (img.width(), img.height());
            let rgba = img.to_rgba8();
            let bytes = rgba.into_raw();
            let data = arboard::ImageData {
                width: w as usize,
                height: h as usize,
                bytes: bytes.into(),
            };
            clipboard.set_image(data).map_err(|e| e.to_string())?;
        }
        "file" | "video" => {
            // 原生写 CF_HDROP 文件列表，同时回退一份路径文本
            let paths: Vec<String> = entry
                .content
                .lines()
                .filter(|p| !p.trim().is_empty())
                .map(String::from)
                .collect();
            if !paths.is_empty() {
                crate::win_clipboard::set_files(&paths)?;
            }
            clipboard
                .set_text(entry.content.clone())
                .map_err(|e| e.to_string())?;
        }
        _ => {
            let rich_html = entry.html_content.as_deref().filter(|h| !h.is_empty());
            match (plain, rich_html) {
                // 带格式：保留 HTML 快照，并附带纯文本作为回退
                (false, Some(html)) => clipboard
                    .set_html(html.to_string(), Some(entry.content.clone()))
                    .map_err(|e| e.to_string())?,
                // 纯文本：只写入纯文本内容
                _ => clipboard
                    .set_text(entry.content.clone())
                    .map_err(|e| e.to_string())?,
            }
        }
    }

    let now = models::now_millis();
    let move_top = state.settings.lock().unwrap().move_to_top_after_paste;
    let delete_after = state.settings.lock().unwrap().delete_after_paste;
    if find_memory(state, id).is_some() {
        let mut mem = state.memory_entries.lock().unwrap();
        if let Some(idx) = mem.iter().position(|x| x.id == id) {
            if delete_after {
                mem.remove(idx);
                reclaim_entry_files(state, &entry);
            } else {
                let e = &mut mem[idx];
                e.last_used_at = now;
                if move_top {
                    e.sort_at = now;
                }
            }
        }
    } else {
        let conn = lock_db(state);
        db::mark_used(&conn, id, move_top, now).map_err(|e| e.to_string())?;
        if delete_after {
            db::delete_entry(&conn, id).map_err(|e| e.to_string())?;
            reclaim_entry_files(state, &entry);
        }
    }
    Ok(entry)
}

/// 只复制最近一条条目到剪贴板，不执行粘贴注入（供全局只复制热键调用）。
pub fn copy_latest_to_clipboard(state: &Arc<AppState>) -> Result<ClipboardEntry, String> {
    let id = {
        let mem = state.memory_entries.lock().unwrap();
        mem.first().map(|e| e.id)
    };
    let id = match id {
        Some(id) => id,
        None => {
            let conn = lock_db(state);
            let list = db::list_entries(
                &conn,
                None,
                None,
                None,
                false,
                None,
                None,
                None,
                true,
                1,
                0,
            )
            .map_err(|e| e.to_string())?;
            list.first().map(|e| e.id).ok_or("暂无剪贴记录")?
        }
    };
    write_entry_to_clipboard(state, id, false)
}

/// 模拟粘贴：按目标窗口解析组合键并经 SendInput 注入。
fn simulate_paste(method: &str) -> Result<(), String> {
    crate::paste::send_paste_input(method)
}

#[tauri::command]
pub fn copy_to_clipboard(
    state: AppStateState,
    id: i64,
    plain: Option<bool>,
) -> Result<(), String> {
    write_entry_to_clipboard(state.inner(), id, plain.unwrap_or(false))?;
    Ok(())
}

/// 粘贴前焦点交还：快捷窗或主面板可见时先隐藏，让焦点回到目标应用，稍候再注入按键。
#[cfg(windows)]
fn restore_focus_before_paste(app: &tauri::AppHandle) {
    // 快捷窗优先：从它触发的粘贴不该顺带把主窗也收起（主窗可能根本没开）
    for label in ["quick", "main"] {
        if let Some(window) = app.get_webview_window(label) {
            if window.is_visible().unwrap_or(false) {
                let _ = window.hide();
                std::thread::sleep(std::time::Duration::from_millis(60));
                break;
            }
        }
    }
}

#[cfg(not(windows))]
fn restore_focus_before_paste(_app: &tauri::AppHandle) {}

/// 瞬时粘贴：把指定条目写入剪贴板并立即注入粘贴，不经过顺序粘贴队列。
#[tauri::command]
pub fn paste_entry(
    app: tauri::AppHandle,
    state: AppStateState,
    id: i64,
    plain: Option<bool>,
) -> Result<(), String> {
    let plain = plain.unwrap_or(false);
    write_entry_to_clipboard(state.inner(), id, plain)?;
    // 面板仍可见时先通知前端发声，避免隐藏后 AudioContext 被挂起吞声。
    let _ = app.emit("audio-feedback", serde_json::json!({ "kind": "paste" }));
    restore_focus_before_paste(&app);
    let paste_method = state.settings.lock().unwrap().paste_method.clone();
    simulate_paste(&paste_method)?;
    Ok(())
}

// ===== 顺序粘贴队列（后端持有，供全局热键逐条粘贴） =====

#[tauri::command]
pub fn queue_list(state: AppStateState) -> Result<Vec<ClipboardEntry>, String> {
    Ok(state.queue.lock().unwrap().clone())
}

#[tauri::command]
pub fn queue_add(
    app: tauri::AppHandle,
    state: AppStateState,
    id: i64,
) -> Result<usize, String> {
    let entry = match find_memory(state.inner(), id) {
        Some(m) => m,
        None => {
            let conn = lock_db(&state);
            db::get_entry(&conn, id).map_err(|e| e.to_string())?.ok_or("条目不存在")?
        }
    };
    let mut q = state.queue.lock().unwrap();
    let was_empty = q.is_empty();
    if !q.iter().any(|x| x.id == entry.id) {
        q.push(entry);
        if q.len() > crate::collector::QUEUE_MAX {
            q.remove(0);
        }
    }
    let len = q.len();
    drop(q);
    if was_empty {
        crate::notify::show(
            state.inner(),
            &app,
            "纳言 PhrasePerch",
            &format!("已加入粘贴队列，共 {} 条", len),
        );
    }
    Ok(len)
}

#[tauri::command]
pub fn queue_remove(state: AppStateState, id: i64) -> Result<usize, String> {
    let mut q = state.queue.lock().unwrap();
    q.retain(|x| x.id != id);
    Ok(q.len())
}

#[tauri::command]
pub fn queue_clear(state: AppStateState) -> Result<(), String> {
    state.queue.lock().unwrap().clear();
    Ok(())
}

/// 粘贴队列下一条：写入剪贴板 → 模拟 Ctrl+V → 出队；队列为空则取最近一条。
pub fn paste_next_inner(
    app: &tauri::AppHandle,
    state: &Arc<AppState>,
    plain: bool,
) -> Result<Option<ClipboardEntry>, String> {
    let front = state.queue.lock().unwrap().first().cloned();
    let target = match front {
        Some(e) => Some(e),
        None => {
            let conn = lock_db(state);
            db::list_entries(&conn, None, None, None, false, None, None, None, true, 1, 0)
                .map_err(|e| e.to_string())?
                .into_iter()
                .next()
        }
    };
    let Some(entry) = target else {
        return Ok(None);
    };
    write_entry_to_clipboard(state, entry.id, plain)?;
    // 面板仍可见、WebView 持焦时先通知前端发声；隐藏后 AudioContext 会被挂起吞声。
    let _ = app.emit("audio-feedback", serde_json::json!({ "kind": "paste" }));
    restore_focus_before_paste(app);
    let paste_method = state.settings.lock().unwrap().paste_method.clone();
    simulate_paste(&paste_method)?;
    let mut q = state.queue.lock().unwrap();
    q.retain(|x| x.id != entry.id);
    Ok(Some(entry))
}

#[tauri::command]
pub fn queue_paste_next(
    app: tauri::AppHandle,
    state: AppStateState,
    plain: Option<bool>,
) -> Result<Option<ClipboardEntry>, String> {
    paste_next_inner(&app, state.inner(), plain.unwrap_or(false))
}

/// 用系统默认应用打开条目：图片直接打开落盘文件，其余内容写入临时 .txt 后打开并监听回写。
#[tauri::command]
pub fn open_external(
    app: tauri::AppHandle,
    state: AppStateState,
    id: i64,
) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;

    let entry = match find_memory(state.inner(), id) {
        Some(m) => m,
        None => {
            let conn = lock_db(&state);
            db::get_entry(&conn, id).map_err(|e| e.to_string())?.ok_or("条目不存在")?
        }
    };

    let is_image = entry.content_type == "image";
    let is_file = entry.content_type == "file";
    let path: std::path::PathBuf = if is_image {
        std::path::PathBuf::from(&entry.content)
    } else if is_file {
        // 打开首个文件；文件不存在时退回其父目录
        let first = entry.content.lines().next().unwrap_or("");
        let p = std::path::PathBuf::from(first);
        if p.exists() {
            p
        } else {
            p.parent()
                .map(|d| d.to_path_buf())
                .unwrap_or_else(std::env::temp_dir)
        }
    } else {
        let name = format!(
            "phraseperch-{}-{}.txt",
            entry.id,
            uuid::Uuid::new_v4()
        );
        let p = std::env::temp_dir().join(name);
        std::fs::write(&p, entry.content.as_bytes()).map_err(|e| e.to_string())?;
        p
    };

    // 统一由系统默认应用打开
    app.opener()
        .open_path(path.to_string_lossy().as_ref(), None::<&str>)
        .map_err(|e| format!("打开默认应用失败：{e}"))?;

    // 文本条目：监听临时文件变更，编辑器保存后回写条目
    if !is_image && !is_file {
        crate::external::register(app, state.inner().clone(), entry.id, path);
    }
    Ok(())
}

/// 用系统默认浏览器打开外链（公告链接等）；仅允许 http/https 协议。
#[tauri::command]
pub fn open_external_url(app: tauri::AppHandle, url: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;

    let u = url.trim().to_string();
    let scheme = u
        .split("://")
        .next()
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if scheme != "http" && scheme != "https" {
        return Err("仅支持 http/https 链接".to_string());
    }
    app.opener()
        .open_url(u, None::<&str>)
        .map_err(|e| format!("打开链接失败：{e}"))?;
    Ok(())
}

/// 保存自定义背景图：复制所选图片到 data_dir/backgrounds，返回存盘绝对路径；
/// 传入空值则清除背景并删除旧文件。
#[tauri::command]
pub fn set_background(
    state: AppStateState,
    source: Option<String>,
) -> Result<String, String> {
    let bg_dir = state.data_dir.join("backgrounds");
    let _ = std::fs::remove_dir_all(&bg_dir);
    std::fs::create_dir_all(&bg_dir).map_err(|e| e.to_string())?;

    let Some(src) = source.filter(|s| !s.trim().is_empty()) else {
        return Ok(String::new());
    };

    let ext = std::path::Path::new(&src)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("png")
        .to_lowercase();
    let ext = if ["png", "jpg", "jpeg", "gif", "webp", "bmp"].contains(&ext.as_str()) {
        ext
    } else {
        "png".to_string()
    };
    let dest = bg_dir.join(format!("background.{ext}"));
    std::fs::copy(&src, &dest).map_err(|e| format!("复制背景图失败：{e}"))?;
    Ok(dest.to_string_lossy().into_owned())
}

/// 只读导入第三方历史库（Ditto / Maccy SQLite），不修改源库。
#[tauri::command]
pub fn import_history_db(
  app: tauri::AppHandle,
  state: AppStateState,
  path: String,
) -> Result<crate::import_history::ImportResult, String> {
  crate::import_history::import_file(&path, state.inner(), Some(&app))
}

/// 更新检查 / 下载安装失败的错误分类 key。
/// 前端据此映射为可读文案，原始后端错误串不直接暴露给用户。
fn classify_update_error(err: &impl std::fmt::Display) -> String {
    let raw = err.to_string().to_lowercase();
    let has = |k: &str| raw.contains(k);
    if has("signature") || has("minisign") || has("signed") || has("public key")
        || has("tampered") || has("mismatch")
    {
        "signature".to_string()
    } else if has("semver") || has("serialization") || has("json") || has("parse")
        || has("url") || has("platform") || has("target")
    {
        "manifest".to_string()
    } else if has("arch") || has("operating system") || has("unsupported") {
        "arch".to_string()
    } else if has("temp") || has("extract") || has("zip") || has("archive") || has("binary")
        || has("privilege") || has("deb") || has("package") || has("install") || has("restore")
        || has("mount")
    {
        "install".to_string()
    } else if has("network") || has("connect") || has("timeout") || has("dns") || has("reqwest")
        || has("fetch") || has("release") || has("endpoint") || has("transport") || has("http")
    {
        "network".to_string()
    } else {
        "unknown".to_string()
    }
}

/// 更新检查状态：updater 插件与 Release 签名清单端点已编译进二进制，
/// `configured` 恒为 true；`available` 由远端 manifest 与本地版本比较得出。
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStatus {
    current_version: String,
    channel: String,
    auto_check: bool,
    configured: bool,
    /// 兼容字段：是否有新版本可用。
    available: bool,
    /// 三态：`available` 有更新 / `up_to_date` 已是最新 / `failed` 检查失败。
    status: String,
    latest_version: String,
    /// 失败时为错误分类 key（network/signature/manifest/arch/install/unknown），否则为空。
    note: String,
}

#[tauri::command]
pub async fn get_update_status(
    app: tauri::AppHandle,
    state: AppStateState<'_>,
) -> Result<UpdateStatus, String> {
    let settings = state.settings.lock().unwrap().clone();
    let current = env!("CARGO_PKG_VERSION").to_string();
    let mut available = false;
    let mut latest_version = current.clone();
    let mut note = String::new();
    let mut status = "up_to_date".to_string();

    let channel = settings.update_channel.clone();

    match build_channel_updater(&app, &channel) {
        Ok(updater) => match updater.check().await {
            Ok(Some(update)) => {
                available = true;
                status = "available".to_string();
                latest_version = update.version.clone();
            }
            Ok(None) => {}
            Err(e) => {
                status = "failed".to_string();
                note = classify_update_error(&e);
            }
        },
        Err(e) => {
            status = "failed".to_string();
            note = e;
        }
    }

    Ok(UpdateStatus {
        current_version: current,
        channel: settings.update_channel,
        auto_check: settings.auto_update_check,
        configured: true,
        available,
        status,
        latest_version,
        note,
    })
}

/// 更新安装包的国内加速镜像前缀。直连 GitHub 为国外主源；
/// 其后为传输加速镜像，仅做链路加速——下载字节统一经 minisign 签名校验，信任根不变。
const UPDATE_MIRROR_PREFIXES: &[&str] = &["https://gh-proxy.org/"];

/// 构造安装包候选下载地址：原始直连优先，其后追加各加速镜像前缀。
fn candidate_download_urls(original: &url::Url) -> Vec<url::Url> {
    let mut urls = vec![original.clone()];
    let raw = original.as_str();
    for prefix in UPDATE_MIRROR_PREFIXES {
        if let Ok(u) = url::Url::parse(&format!("{prefix}{raw}")) {
            urls.push(u);
        }
    }
    urls
}

/// 构造某渠道的清单端点：GitHub 直连优先，其后追加加速镜像前缀回退。
/// stable 走 `latest` Release 的 `latest.json`；beta 走常驻 `beta` tag Release 的 `beta.json`，
/// 与稳定版 latest 资产分离，避免渠道混挂。
fn channel_endpoints(channel: &str) -> Vec<url::Url> {
    let base: String = if channel.eq_ignore_ascii_case("beta") {
        "https://github.com/wj5666619/phraseperch/releases/download/beta/beta.json"
    } else {
        "https://github.com/wj5666619/phraseperch/releases/latest/download/latest.json"
    }
    .to_string();
    let proxy = format!("https://gh-proxy.org/{base}");
    [base, proxy]
        .into_iter()
        .filter_map(|u| url::Url::parse(&u).ok())
        .collect()
}

/// 按当前渠道构建 updater：用渠道端点覆盖配置中的固定清单，检查与下载共用同一渠道。
fn build_channel_updater(
    app: &tauri::AppHandle,
    channel: &str,
) -> Result<tauri_plugin_updater::Updater, String> {
    app.updater_builder()
        .endpoints(channel_endpoints(channel))
        .map_err(|e| classify_update_error(&e))?
        .build()
        .map_err(|e| classify_update_error(&e))
}

/// 下载并安装已检测到的更新。下载进度经 `update-download-progress` 事件推送，
/// 下载完成推送 `update-download-finished`；Windows 下安装器启动后应用会自行退出。
/// 安装包依次经直连与加速镜像下载，任一源成功且签名校验通过即安装。
#[tauri::command]
pub async fn download_and_install(
    app: tauri::AppHandle,
    state: AppStateState<'_>,
) -> Result<(), String> {
    let channel = state.settings.lock().unwrap().update_channel.clone();
    let updater = build_channel_updater(&app, &channel)?;
    let Some(update) = updater.check().await.map_err(|e| classify_update_error(&e))? else {
        return Err("no_update".to_string());
    };

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .user_agent("PhrasePerch-Updater")
        .build()
        .map_err(|e| classify_update_error(&e))?;

    let progress_app = app.clone();
    let finish_app = app.clone();
    let candidates = candidate_download_urls(&update.download_url);
    let mut last_error = "network".to_string();
    let mut verified_bytes: Option<Vec<u8>> = None;

    for url in candidates {
        let resp = match client.get(url).send().await {
            Ok(r) => r,
            Err(e) => {
                last_error = classify_update_error(&e);
                continue;
            }
        };
        if !resp.status().is_success() {
            last_error = format!("network: status {}", resp.status());
            continue;
        }
        let total: Option<u64> = resp
            .headers()
            .get("Content-Length")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse().ok());

        let mut buf: Vec<u8> = Vec::new();
        let mut downloaded: u64 = 0;
        let mut stream = resp.bytes_stream();
        let mut source_failed = false;
        while let Some(chunk) = futures_util::StreamExt::next(&mut stream).await {
            match chunk {
                Ok(c) => {
                    downloaded = downloaded.saturating_add(c.len() as u64);
                    buf.extend_from_slice(&c);
                    let _ = progress_app.emit(
                        "update-download-progress",
                        serde_json::json!({ "downloaded": downloaded, "total": total }),
                    );
                }
                Err(e) => {
                    last_error = classify_update_error(&e);
                    source_failed = true;
                    break;
                }
            }
        }
        if source_failed {
            continue;
        }
        // 签名校验：任何镜像下载的字节都必须通过同一 minisign 校验，防投毒与损坏。
        if let Err(e) = update.verify(&buf) {
            last_error = classify_update_error(&e);
            continue;
        }
        verified_bytes = Some(buf);
        break;
    }

    let bytes = verified_bytes.ok_or(last_error)?;
    let _ = finish_app.emit("update-download-finished", serde_json::json!({}));
    update.install(bytes).map_err(|e| classify_update_error(&e))?;

    Ok(())
}

// 系统蜂鸣兜底：WebView2 内 WebAudio 被自动播放策略挂起或不可用时，
// 由后端走 user32 MessageBeep 给出一次短促系统提示音。
#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    fn MessageBeep(u_type: u32) -> i32;
}

#[tauri::command]
pub fn play_beep() -> Result<(), String> {
    #[cfg(windows)]
    unsafe {
        // MB_OK：普通提示音；返回值不影响流程，失败静默。
        MessageBeep(0);
    }
    Ok(())
}

// ===== 选中条目导出（Markdown / 纯文本 / CSV） =====

/// CSV 单元格转义：含逗号、引号或换行时用双引号包裹，内部引号翻倍。
fn csv_cell(raw: &str) -> String {
    if raw.contains(',') || raw.contains('"') || raw.contains('\n') || raw.contains('\r') {
        format!("\"{}\"", raw.replace('"', "\"\""))
    } else {
        raw.to_string()
    }
}

/// 毫秒时间戳 → `2026-12-24 05:12:03`（按 UTC，导出靠时间排序不靠时区）。
fn stamp(ms: i64) -> String {
    let (y, mo, d, h, mi, s) = crate::backup::ymd_hms(ms);
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}:{s:02}")
}

/// 把选中条目按指定格式写到文件，返回导出条数。只读，不改库。
#[tauri::command]
pub fn export_entries_to_file(
    state: AppStateState,
    ids: Vec<i64>,
    format: String,
    path: String,
) -> Result<usize, String> {
    let mut items: Vec<ClipboardEntry> = Vec::new();
    {
        let conn = lock_db(&state);
        for id in &ids {
            if let Ok(Some(e)) = db::get_entry(&conn, *id) {
                items.push(e);
            }
        }
    }
    // 导出按时间倒序，和列表里看到的顺序一致
    items.sort_by(|a, b| b.timestamp.cmp(&a.timestamp));

    let mut out = String::new();
    match format.as_str() {
        "csv" => {
            out.push_str("时间,类型,来源,标签,内容\n");
            for e in &items {
                out.push_str(&format!(
                    "{},{},{},{},{}\n",
                    csv_cell(&stamp(e.timestamp)),
                    csv_cell(&e.content_type),
                    csv_cell(&e.source_app),
                    csv_cell(&e.tags.join("; ")),
                    csv_cell(&e.content),
                ));
            }
        }
        "txt" => {
            for (i, e) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str("\n---\n\n");
                }
                let source = if e.source_app.is_empty() {
                    "未知来源"
                } else {
                    e.source_app.as_str()
                };
                out.push_str(&format!(
                    "[{}] {} · {} · {}\n\n{}\n",
                    i + 1,
                    stamp(e.timestamp),
                    source,
                    e.content_type,
                    e.content
                ));
            }
        }
        _ => {
            out.push_str(&format!(
                "# PhrasePerch 导出（{}）\n\n共 {} 条。\n\n",
                stamp(models::now_millis()),
                items.len()
            ));
            for (i, e) in items.iter().enumerate() {
                let source = if e.source_app.is_empty() {
                    "未知来源"
                } else {
                    e.source_app.as_str()
                };
                out.push_str(&format!(
                    "## {}. {} · {}\n\n",
                    i + 1,
                    source,
                    stamp(e.timestamp)
                ));
                if !e.tags.is_empty() {
                    out.push_str(&format!("标签：{}\n\n", e.tags.join(" · ")));
                }
                out.push_str(&format!("{}\n\n", e.content));
                if !e.note.trim().is_empty() {
                    out.push_str(&format!("> 备注：{}\n\n", e.note.trim()));
                }
                out.push_str("---\n\n");
            }
        }
    }

    std::fs::write(&path, out).map_err(|e| e.to_string())?;
    Ok(items.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_endpoints_split_by_channel() {
        let stable = channel_endpoints("stable");
        let beta = channel_endpoints("beta");
        assert_eq!(stable.len(), 2);
        assert_eq!(beta.len(), 2);
        assert!(stable[0].as_str().contains("/releases/latest/download/latest.json"));
        assert!(beta[0].as_str().contains("/releases/download/beta/beta.json"));
        assert!(stable[1].as_str().starts_with("https://gh-proxy.org/"));
        assert!(beta[1].as_str().starts_with("https://gh-proxy.org/"));

        // 非法渠道回落 stable 清单
        let fallback = channel_endpoints("bogus");
        assert!(fallback[0].as_str().contains("/releases/latest/download/latest.json"));
    }
}
