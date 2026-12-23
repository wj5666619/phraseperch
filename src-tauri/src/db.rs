use crate::crypto;
use crate::models::ClipboardEntry;
use rusqlite::{params, Connection, Result};
use std::collections::HashSet;
use std::path::PathBuf;

/// 文本类条目（非图片/文件/视频）内容入库加密；图片/文件/视频的磁盘路径保持明文。
fn is_textual(ctype: &str) -> bool {
    !matches!(ctype, "image" | "file" | "video")
}

/// 读出后解密：开关关闭或密钥未载入时保持原值；密文解不开则容错保留原值。
fn decrypt_entry(v: String) -> String {
    if !crypto::entries_encryption_enabled() || !crypto::is_entry_encrypted(&v) {
        return v;
    }
    let Some(key) = crypto::runtime_key() else { return v; };
    crypto::open_entry(&key, &v).unwrap_or(v)
}

/// 入库前加密：仅文本类条目；无密钥时保持明文，避免丢数据。
fn encrypt_entry(text: &str, ctype: &str) -> String {
    if !crypto::entries_encryption_enabled() || !is_textual(ctype) {
        return text.to_string();
    }
    let Some(key) = crypto::runtime_key() else { return text.to_string(); };
    crypto::seal_entry(&key, text)
}

/// 解密后条目是否命中全部关键词（大小写不敏感，匹配正文/预览/来源应用/标签）。
fn entry_matches(e: &ClipboardEntry, needles: &[String]) -> bool {
    if needles.is_empty() {
        return true;
    }
    let content = e.content.to_lowercase();
    let preview = e.preview.to_lowercase();
    let app = e.source_app.to_lowercase();
    let tags: Vec<String> = e.tags.iter().map(|t| t.to_lowercase()).collect();
    needles.iter().all(|n| {
        content.contains(n)
            || preview.contains(n)
            || app.contains(n)
            || tags.iter().any(|t| t.contains(n))
    })
}

pub fn init_db(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS entries (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            content_type TEXT NOT NULL,
            content TEXT NOT NULL,
            html_content TEXT,
            source_app TEXT NOT NULL DEFAULT '',
            source_app_path TEXT,
            thumbnail TEXT,
            timestamp INTEGER NOT NULL,
            created_at INTEGER NOT NULL,
            last_used_at INTEGER NOT NULL DEFAULT 0,
            sort_at INTEGER NOT NULL,
            preview TEXT NOT NULL,
            is_pinned INTEGER NOT NULL DEFAULT 0,
            is_favorite INTEGER NOT NULL DEFAULT 0,
            is_external INTEGER NOT NULL DEFAULT 0,
            pinned_order INTEGER NOT NULL DEFAULT 0,
            tags TEXT NOT NULL DEFAULT '[]',
            note TEXT NOT NULL DEFAULT '',
            use_count INTEGER NOT NULL DEFAULT 0
        );
        CREATE INDEX IF NOT EXISTS idx_entries_sort ON entries(sort_at DESC);
        "#,
    )?;
    migrate(conn)
}

/// 轻量迁移：为旧库补齐后期新增的列。
fn migrate(conn: &Connection) -> Result<()> {
    let cols: Vec<String> = conn
        .prepare("PRAGMA table_info(entries)")?
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<Result<Vec<_>, _>>()?;
    if !cols.contains(&"thumbnail".to_string()) {
        conn.execute_batch("ALTER TABLE entries ADD COLUMN thumbnail TEXT")?;
    }
    if !cols.contains(&"is_external".to_string()) {
        conn.execute_batch("ALTER TABLE entries ADD COLUMN is_external INTEGER NOT NULL DEFAULT 0")?;
    }
    if !cols.contains(&"pinned_order".to_string()) {
        conn.execute_batch("ALTER TABLE entries ADD COLUMN pinned_order INTEGER NOT NULL DEFAULT 0")?;
    }
    if !cols.contains(&"device_id".to_string()) {
        conn.execute_batch("ALTER TABLE entries ADD COLUMN device_id TEXT NOT NULL DEFAULT ''")?;
    }
    if !cols.contains(&"device_name".to_string()) {
        conn.execute_batch("ALTER TABLE entries ADD COLUMN device_name TEXT NOT NULL DEFAULT ''")?;
    }
    // 图片文字（OCR）：让截图里的内容也能被关键词搜到。
    // 仅在不开启条目加密时写入，避免把图片里的敏感文字明文落到库里。
    if !cols.contains(&"ocr_text".to_string()) {
        conn.execute_batch("ALTER TABLE entries ADD COLUMN ocr_text TEXT NOT NULL DEFAULT ''")?;
    }
    Ok(())
}

fn row_to_entry(row: &rusqlite::Row) -> Result<ClipboardEntry> {
    let tags_json: String = row.get("tags")?;
    let tags: Vec<String> = serde_json::from_str(&tags_json).unwrap_or_default();
    let content = decrypt_entry(row.get::<_, String>("content")?);
    let html_content: Option<String> = row
        .get::<_, Option<String>>("html_content")?
        .map(decrypt_entry);
    Ok(ClipboardEntry {
        id: row.get("id")?,
        content_type: row.get("content_type")?,
        content,
        html_content,
        source_app: row.get("source_app")?,
        source_app_path: row.get("source_app_path")?,
        thumbnail: row.get("thumbnail")?,
        timestamp: row.get("timestamp")?,
        created_at: row.get("created_at")?,
        last_used_at: row.get("last_used_at")?,
        sort_at: row.get("sort_at")?,
        preview: row.get("preview")?,
        is_pinned: row.get::<_, i64>("is_pinned")? != 0,
        is_favorite: row.get::<_, i64>("is_favorite")? != 0,
        is_external: row.get::<_, i64>("is_external")? != 0,
        pinned_order: row.get("pinned_order").unwrap_or(0),
        file_preview_exists: true,
        app_icon: None,
        file_icon: None,
        tags,
        note: row.get("note")?,
        use_count: row.get("use_count")?,
        device_id: row.get::<_, String>("device_id").unwrap_or_default(),
        device_name: row.get::<_, String>("device_name").unwrap_or_default(),
        file_refs: Vec::new(),
        ocr_text: row.get::<_, String>("ocr_text").unwrap_or_default(),
    })
}

pub fn exists(conn: &Connection, ctype: &str, content: &str) -> Result<bool> {
    let mut stmt = conn
        .prepare("SELECT 1 FROM entries WHERE content_type = ?1 AND content = ?2 LIMIT 1")?;
    let mut rows = stmt.query_map(params![ctype, content], |_| Ok(()))?;
    Ok(rows.next().is_some())
}

pub fn insert_entry(conn: &Connection, e: &ClipboardEntry) -> Result<i64> {
    let tags_json = serde_json::to_string(&e.tags).unwrap_or_else(|_| "[]".to_string());
    let content = encrypt_entry(&e.content, &e.content_type);
    let html_content = e
        .html_content
        .as_deref()
        .map(|h| encrypt_entry(h, &e.content_type));
    conn.execute(
        r#"INSERT INTO entries
            (content_type, content, html_content, source_app, source_app_path, thumbnail,
             timestamp, created_at, last_used_at, sort_at, preview,
             is_pinned, is_favorite, is_external, pinned_order, tags, note, use_count,
             device_id, device_name)
           VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20)"#,
        params![
            e.content_type,
            content,
            html_content,
            e.source_app,
            e.source_app_path,
            e.thumbnail,
            e.timestamp,
            e.created_at,
            e.last_used_at,
            e.sort_at,
            e.preview,
            e.is_pinned as i64,
            e.is_favorite as i64,
            e.is_external as i64,
            e.pinned_order,
            tags_json,
            e.note,
            e.use_count,
            e.device_id,
            e.device_name,
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

#[allow(clippy::too_many_arguments)]
pub fn list_entries(
    conn: &Connection,
    search: Option<&str>,
    type_filter: Option<&str>,
    tag: Option<&str>,
    favorites_only: bool,
    source_app: Option<&str>,
    start_ts: Option<i64>,
    end_ts: Option<i64>,
    sort_desc: bool,
    limit: i64,
    offset: i64,
) -> Result<Vec<ClipboardEntry>> {
    let enc = crypto::entries_encryption_enabled();
    let mut sql = String::from("SELECT * FROM entries WHERE 1=1");
    let mut args: Vec<rusqlite::types::Value> = Vec::new();

    let q = search.filter(|s| !s.trim().is_empty());
    // 多个关键词按空格拆开、全部命中才算命中（"chrome 验证码" 只留下两者都有的条目），
    // 比整串当子串更符合直觉：用户不会为了搜两个词先去对齐它们在正文里的先后顺序。
    let needles: Vec<String> = q
        .map(|raw| {
            raw.split_whitespace()
                .filter(|w| !w.is_empty())
                .map(|w| w.to_lowercase())
                .collect()
        })
        .unwrap_or_default();

    if !needles.is_empty() && !enc {
        for word in &needles {
            sql.push_str(
                " AND (content LIKE ? OR source_app LIKE ? OR tags LIKE ? OR preview LIKE ? OR ocr_text LIKE ?)",
            );
            let like = format!("%{word}%");
            for _ in 0..5 {
                args.push(like.clone().into());
            }
        }
    } else if !needles.is_empty() {
        // 密文正文无法 SQL 模糊匹配，正文匹配交内存解密复核；来源应用/标签/预览为明文，先 SQL 粗筛缩小候选集。
        for word in &needles {
            sql.push_str(" AND (source_app LIKE ? OR tags LIKE ? OR preview LIKE ?)");
            let like = format!("%{word}%");
            for _ in 0..3 {
                args.push(like.clone().into());
            }
        }
    }
    if let Some(t) = type_filter.filter(|s| !s.is_empty()) {
        sql.push_str(" AND content_type = ?");
        args.push(t.to_string().into());
    }
    if favorites_only {
        sql.push_str(" AND is_favorite = 1");
    }
    if let Some(tg) = tag.filter(|s| !s.is_empty()) {
        sql.push_str(" AND tags LIKE ?");
        args.push(format!("%\"{tg}\"%").into());
    }
    if let Some(app) = source_app.filter(|s| !s.is_empty()) {
        sql.push_str(" AND source_app = ?");
        args.push(app.to_string().into());
    }
    if let Some(start) = start_ts {
        sql.push_str(" AND timestamp >= ?");
        args.push(start.into());
    }
    if let Some(end) = end_ts {
        sql.push_str(" AND timestamp < ?");
        args.push(end.into());
    }

    let order = if sort_desc { "DESC" } else { "ASC" };
    // 相关性优先于时间：搜「密码」时，正文就叫「密码」的条目应该排在长文里顺带提到它的条目前面。
    // 只用第一个关键词算相关度（多词时它最可能是用户"真正想找的东西"），同档内仍按置顶/时间。
    let mut order_clause = String::new();
    if !enc {
        if let Some(first) = needles.first() {
            order_clause.push_str(
                " ORDER BY CASE WHEN content = ? THEN 0 WHEN content LIKE ? THEN 1 WHEN content LIKE ? THEN 2 ELSE 3 END ASC,",
            );
            args.push(first.clone().into());
            args.push(format!("{first}%").into());
            args.push(format!("%{first}%").into());
        } else {
            order_clause.push_str(" ORDER BY");
        }
    } else {
        order_clause.push_str(" ORDER BY");
    }
    order_clause.push_str(&format!(
        " is_pinned DESC, CASE WHEN is_pinned = 1 THEN pinned_order ELSE sort_at END {order}, sort_at {order}"
    ));

    // 加密开启且按关键词搜索：密文正文无法下推 SQL，流式遍历候选、逐条解密复核，
    // 命中累计到「偏移 + 页大小」即提前停止，避免全量解密物化后再过滤。
    if enc && !needles.is_empty() {
        sql.push_str(&order_clause);
        let mut stmt = conn.prepare(&sql)?;
        let need = offset.max(0) as usize + limit.max(0) as usize;
        let mut filtered: Vec<ClipboardEntry> = Vec::with_capacity(need.min(128));
        let rows = stmt.query_map(rusqlite::params_from_iter(args.iter()), row_to_entry)?;
        for row in rows {
            let e = row?;
            if entry_matches(&e, &needles) {
                filtered.push(e);
                if filtered.len() >= need {
                    break;
                }
            }
        }
        let start = offset.max(0) as usize;
        Ok(filtered.into_iter().skip(start).take(limit.max(0) as usize).collect())
    } else {
        // 用匿名占位符：前面的筛选条件也是匿名 `?`，混用 `?1/?2` 会让 SQLite 参数下标错位
        // （带任一筛选条件时就会报 "Wrong number of parameters passed to query"）。
        sql.push_str(&format!("{order_clause} LIMIT ? OFFSET ?"));
        let params: Vec<rusqlite::types::Value> =
            args.into_iter().chain([limit.into(), offset.into()]).collect();
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(params.iter()), row_to_entry)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }
}

pub fn get_entry(conn: &Connection, id: i64) -> Result<Option<ClipboardEntry>> {
    let mut stmt = conn.prepare("SELECT * FROM entries WHERE id = ?1")?;
    let mut rows = stmt.query_map(params![id], row_to_entry)?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

pub fn delete_entry(conn: &Connection, id: i64) -> Result<()> {
    conn.execute("DELETE FROM entries WHERE id = ?1", params![id])?;
    Ok(())
}

/// 写入图片文字（OCR 结果），只更新这一列，不动条目其它状态。
pub fn set_ocr_text(conn: &Connection, id: i64, text: &str) -> Result<()> {
    conn.execute(
        "UPDATE entries SET ocr_text = ?1 WHERE id = ?2",
        params![text, id],
    )?;
    Ok(())
}

/// 读取某条的图片文字，供详情面板按需展示（列表不携带，省流量）。
pub fn ocr_text_of(conn: &Connection, id: i64) -> Result<String> {
    let mut stmt = conn.prepare("SELECT ocr_text FROM entries WHERE id = ?1")?;
    let mut rows = stmt.query_map(params![id], |r| r.get::<_, String>(0))?;
    Ok(rows.next().transpose()?.unwrap_or_default())
}

/// 统计仍引用某图片路径（content 或 thumbnail）的条目数；同指纹图片被多条目共享，
/// 仅当引用归零才可删除文件，避免删掉其他同图条目仍在使用的图。
pub fn count_image_refs(conn: &Connection, path: &str) -> Result<i64> {
    let mut stmt = conn
        .prepare("SELECT COUNT(*) FROM entries WHERE content = ?1 OR thumbnail = ?1")?;
    let n: i64 = stmt.query_row(params![path], |r| r.get(0))?;
    Ok(n)
}

/// 清扫 files/ 下不被任何条目引用的回补副本与临时文件；清空的指纹目录一并移除。
pub fn prune_files_orphans(conn: &Connection, files_root: &PathBuf) -> Result<()> {
    let all = list_entries(
        conn,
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
    )?;
    let mut referenced: HashSet<String> = HashSet::new();
    for e in all {
        for raw in e.content.lines() {
            let p = raw.trim().to_string();
            if !p.is_empty() {
                referenced.insert(p);
            }
        }
    }
    let Ok(entries) = std::fs::read_dir(files_root) else {
        return Ok(());
    };
    for dir in entries.flatten() {
        let path = dir.path();
        if path.is_dir() {
            let mut kept = false;
            let Ok(sub) = std::fs::read_dir(&path) else {
                continue;
            };
            for f in sub.flatten() {
                let fp = f.path();
                let fp_s = fp.to_string_lossy().into_owned();
                if referenced.contains(&fp_s) {
                    kept = true;
                    continue;
                }
                let _ = std::fs::remove_file(&fp);
            }
            if !kept {
                let _ = std::fs::remove_dir(&path);
            }
        } else {
            let ps = path.to_string_lossy().into_owned();
            if !referenced.contains(&ps) {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
    Ok(())
}

/// 清扫 images/ 与 thumbs/ 下不被任何条目引用的孤儿缓存文件；返回 (条目数, 已删文件数)。
pub fn prune_image_cache(conn: &Connection, data_dir: &PathBuf) -> Result<(usize, usize)> {
    let all = list_entries(
        conn,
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
    )?;
    let mut referenced: HashSet<String> = HashSet::new();
    for e in &all {
        for raw in e.content.lines() {
            let p = raw.trim();
            if !p.is_empty() {
                referenced.insert(p.to_string());
            }
        }
        if let Some(t) = &e.thumbnail {
            referenced.insert(t.clone());
        }
    }

    let mut removed = 0usize;
    for sub in ["thumbs", "images"] {
        let root = data_dir.join(sub);
        let Ok(entries) = std::fs::read_dir(&root) else {
            continue;
        };
        for f in entries.flatten() {
            let fp = f.path();
            let fp_s = fp.to_string_lossy().into_owned();
            if !referenced.contains(&fp_s) {
                let _ = std::fs::remove_file(&fp);
                removed += 1;
            }
        }
    }
    Ok((all.len(), removed))
}

pub fn clear_history(conn: &Connection, keep_pinned: bool) -> Result<()> {
    if keep_pinned {
        conn.execute("DELETE FROM entries WHERE is_pinned = 0", [])?;
    } else {
        conn.execute("DELETE FROM entries", [])?;
    }
    Ok(())
}

pub fn toggle_pin(conn: &Connection, id: i64) -> Result<bool> {
    let currently_pinned = get_entry(conn, id)?.map(|e| e.is_pinned).unwrap_or(false);
    if currently_pinned {
        // 取消置顶：排序序号归零
        conn.execute(
            "UPDATE entries SET is_pinned = 0, pinned_order = 0 WHERE id = ?1",
            params![id],
        )?;
    } else {
        // 置顶：排在现有置顶条目之后，取最大序号 +1
        conn.execute(
            "UPDATE entries SET is_pinned = 1, \
             pinned_order = (SELECT COALESCE(MAX(pinned_order), 0) + 1 FROM entries WHERE is_pinned = 1) \
             WHERE id = ?1",
            params![id],
        )?;
    }
    Ok(get_entry(conn, id)?.map(|e| e.is_pinned).unwrap_or(false))
}

/// 批量更新置顶条目手动排序序号（orders: 条目 id → 新序号）。
pub fn update_pinned_order(conn: &Connection, orders: &[(i64, i64)]) -> Result<()> {
    for (id, order) in orders {
        conn.execute(
            "UPDATE entries SET pinned_order = ?2 WHERE id = ?1",
            params![id, order],
        )?;
    }
    Ok(())
}

pub fn toggle_favorite(conn: &Connection, id: i64) -> Result<bool> {
    conn.execute(
        "UPDATE entries SET is_favorite = 1 - is_favorite WHERE id = ?1",
        params![id],
    )?;
    Ok(get_entry(conn, id)?.map(|e| e.is_favorite).unwrap_or(false))
}

pub fn update_tags(conn: &Connection, id: i64, tags: &[String]) -> Result<()> {
    let tags_json = serde_json::to_string(tags).unwrap_or_else(|_| "[]".to_string());
    conn.execute(
        "UPDATE entries SET tags = ?1 WHERE id = ?2",
        params![tags_json, id],
    )?;
    Ok(())
}

/// 全局重命名标签：把所有条目里的旧标签替换为新标签，重复标签去重合并。
pub fn rename_tag(conn: &Connection, old: &str, new: &str) -> Result<()> {
    let mut stmt = conn.prepare("SELECT id, tags FROM entries")?;
    let rows: Vec<(i64, String)> = stmt
        .query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    for (id, tags_json) in rows {
        let tags: Vec<String> = serde_json::from_str(&tags_json).unwrap_or_default();
        if !tags.iter().any(|t| t == old) {
            continue;
        }
        let mut next: Vec<String> = Vec::new();
        for t in tags {
            let push = if t == old { new } else { &t };
            if !next.contains(&push.to_string()) {
                next.push(push.to_string());
            }
        }
        update_tags(conn, id, &next)?;
    }
    Ok(())
}

pub fn update_note(conn: &Connection, id: i64, note: &str) -> Result<()> {
    conn.execute(
        "UPDATE entries SET note = ?1 WHERE id = ?2",
        params![note, id],
    )?;
    Ok(())
}

/// 外部编辑器回写：更新条目正文与预览（不改动标签/备注/置顶）。
pub fn update_content(
    conn: &Connection,
    id: i64,
    content: &str,
    preview: &str,
) -> Result<()> {
    let ctype: String = conn
        .query_row("SELECT content_type FROM entries WHERE id = ?1", params![id], |r| r.get(0))
        .unwrap_or_else(|_| "text".to_string());
    let cipher = encrypt_entry(content, &ctype);
    conn.execute(
        "UPDATE entries SET content = ?1, preview = ?2 WHERE id = ?3",
        params![cipher, preview, id],
    )?;
    Ok(())
}

pub fn mark_used(conn: &Connection, id: i64, move_to_top: bool, now: i64) -> Result<()> {
    if move_to_top {
        conn.execute(
            "UPDATE entries SET last_used_at = ?1, sort_at = ?1, use_count = use_count + 1 WHERE id = ?2",
            params![now, id],
        )?;
    } else {
        conn.execute(
            "UPDATE entries SET last_used_at = ?1, use_count = use_count + 1 WHERE id = ?2",
            params![now, id],
        )?;
    }
    Ok(())
}

pub fn prune(conn: &Connection, limit: i64) -> Result<()> {
    conn.execute(
        "DELETE FROM entries WHERE is_pinned = 0 AND id NOT IN (
            SELECT id FROM entries ORDER BY is_pinned DESC, sort_at DESC LIMIT ?1
        )",
        params![limit],
    )?;
    Ok(())
}

/// 清理非置顶且超过保留天数的条目（days<=0 不过期）。
pub fn prune_expired(conn: &Connection, days: i64, now: i64) -> Result<()> {
    if days <= 0 {
        return Ok(());
    }
    let cutoff = now - days * 24 * 60 * 60 * 1000;
    conn.execute(
        "DELETE FROM entries WHERE is_pinned = 0 AND sort_at < ?1",
        params![cutoff],
    )?;
    Ok(())
}

/// 批量迁移条目内容：`encrypt=true` 历史明文转密文，`false` 密文转回明文。
/// 仅处理文本类条目；图片/文件/视频路径保持明文。密钥未载入时返回 0。
/// 返回发生变更的条目数。
pub fn migrate_entries(conn: &Connection, encrypt: bool) -> Result<usize> {
    let Some(key) = crypto::runtime_key() else { return Ok(0) };
    // 开启加密时顺手清掉图片文字：它一直是明文索引，留着就绕过了加密的意义。
    if encrypt {
        conn.execute("UPDATE entries SET ocr_text = '' WHERE ocr_text <> ''", [])?;
    }
    let mut stmt = conn.prepare(
        "SELECT id, content_type, content, html_content FROM entries",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, Option<String>>(3)?,
        ))
    })?;
    let mut changed = 0usize;
    for row in rows {
        let (id, ctype, content, html) = row?;
        if !is_textual(&ctype) {
            continue;
        }
        let new_content = if encrypt {
            if crypto::is_entry_encrypted(&content) {
                content
            } else {
                crypto::seal_entry(&key, &content)
            }
        } else {
            crypto::open_entry(&key, &content).unwrap_or(content)
        };
        let new_html = match html {
            Some(h) => Some(if encrypt {
                if crypto::is_entry_encrypted(&h) { h } else { crypto::seal_entry(&key, &h) }
            } else {
                crypto::open_entry(&key, &h).unwrap_or(h)
            }),
            None => None,
        };
        conn.execute(
            "UPDATE entries SET content = ?1, html_content = ?2 WHERE id = ?3",
            params![new_content, new_html, id],
        )?;
        changed += 1;
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mem() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        init_db(&conn).unwrap();
        conn
    }

    fn entry(ctype: &str, content: &str, preview: &str, sort_at: i64) -> ClipboardEntry {
        ClipboardEntry {
            id: 0,
            content_type: ctype.to_string(),
            content: content.to_string(),
            html_content: None,
            source_app: String::new(),
            source_app_path: None,
            thumbnail: None,
            timestamp: sort_at,
            created_at: sort_at,
            last_used_at: 0,
            sort_at,
            preview: preview.to_string(),
            is_pinned: false,
            is_favorite: false,
            is_external: false,
            pinned_order: 0,
            file_preview_exists: true,
            app_icon: None,
            file_icon: None,
            tags: Vec::new(),
            note: String::new(),
            use_count: 0,
            device_id: String::new(),
            device_name: String::new(),
            ocr_text: String::new(),
            file_refs: Vec::new(),
        }
    }

    fn search_all(conn: &Connection, kw: &str) -> Vec<ClipboardEntry> {
        list_entries(conn, Some(kw), None, None, false, None, None, None, true, 50, 0).unwrap()
    }

    #[test]
    fn multi_keyword_needs_all_words() {
        let conn = mem();
        insert_entry(&conn, &entry("text", "chrome 验证码 834291", "chrome 验证码", 1)).unwrap();
        insert_entry(&conn, &entry("text", "验证码 111111", "验证码", 2)).unwrap();
        insert_entry(&conn, &entry("text", "chrome 已更新", "chrome", 3)).unwrap();

        let hit = search_all(&conn, "chrome 验证码");
        assert_eq!(hit.len(), 1);
        assert_eq!(hit[0].content, "chrome 验证码 834291");

        // 顺序无关：两个词换个先后还是同一条
        let hit2 = search_all(&conn, "验证码 chrome");
        assert_eq!(hit2.len(), 1);
    }

    #[test]
    fn exact_match_ranks_before_contains() {
        let conn = mem();
        // 完全等于关键词的条目更旧，也要排在更晚入库的长文之前
        insert_entry(&conn, &entry("text", "密码", "密码", 1)).unwrap();
        insert_entry(&conn, &entry("text", "我的密码是 abc123", "我的密码", 2)).unwrap();

        let hit = search_all(&conn, "密码");
        assert_eq!(hit.len(), 2);
        assert_eq!(hit[0].content, "密码");
    }

    #[test]
    fn ocr_text_is_searchable() {
        let conn = mem();
        let id = insert_entry(&conn, &entry("image", r"D:\tmp\shot.png", "图片", 1)).unwrap();
        insert_entry(&conn, &entry("text", "无关内容", "无关", 2)).unwrap();
        set_ocr_text(&conn, id, "收款码 834291").unwrap();

        let hit = search_all(&conn, "834291");
        assert_eq!(hit.len(), 1);
        assert_eq!(hit[0].content_type, "image");
        assert_eq!(ocr_text_of(&conn, id).unwrap(), "收款码 834291");
    }

    #[test]
    fn ocr_column_exists_after_migration() {
        let conn = mem();
        let n: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('entries') WHERE name = 'ocr_text'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 1);
    }
}