//! 第三方剪贴板历史只读导入：Ditto（Windows，SQLite `Main` 表）与 Maccy（macOS，SwiftData/Core Data 容错探测）。
//! 全程以只读方式打开源库，不写入、不修改原始数据库；导入条目经分类、预览生成后与本地库查重入列。

use crate::classify;
use crate::crypto;
use crate::db;
use crate::models::{self, ClipboardEntry};
use crate::state::AppState;
use rusqlite::Connection;
use std::path::Path;
use std::sync::Arc;

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
  /// 探测到的来源：ditto / maccy / unknown
  pub source: String,
  /// 源库中可读条目总数
  pub total: i64,
  /// 实际导入条数
  pub imported: i64,
  /// 跳过条数（空内容 / 重复 / 写入失败合计，兼容旧前端）
  pub skipped: i64,
  /// 跳过：空内容
  pub skipped_empty: i64,
  /// 跳过：与本地重复
  pub skipped_dup: i64,
  /// 跳过：写入失败
  pub skipped_failed: i64,
}

/// 一条从源库解析出的原始内容。
struct RawRow {
  text: String,
  ts: i64,
  source_app: String,
  html: Option<String>,
}

fn list_tables(conn: &Connection) -> Result<Vec<String>, String> {
  let mut stmt = conn
    .prepare("SELECT name FROM sqlite_master WHERE type = 'table'")
    .map_err(|e| e.to_string())?;
  let rows = stmt
    .query_map([], |row| row.get::<_, String>(0))
    .map_err(|e| e.to_string())?;
  let mut out = Vec::new();
  for r in rows {
    out.push(r.map_err(|e| e.to_string())?);
  }
  Ok(out)
}

fn pick_col<'a>(names: &'a [String], candidates: &[&str]) -> Option<&'a String> {
  names
    .iter()
    .find(|n| candidates.iter().any(|c| n.eq_ignore_ascii_case(c)))
}

fn row_text(row: &rusqlite::Row, name: &str) -> String {
  row
    .get::<_, Option<String>>(name)
    .ok()
    .flatten()
    .unwrap_or_default()
}

fn row_number(row: &rusqlite::Row, name: &str) -> Option<f64> {
  if let Ok(Some(v)) = row.get::<_, Option<f64>>(name) {
    return Some(v);
  }
  if let Ok(Some(v)) = row.get::<_, Option<i64>>(name) {
    return Some(v as f64);
  }
  None
}

/// 宽松时间戳归一：源库可能存秒、毫秒或 Core Data 参考日期；无法识别时退回当前时间。
fn normalize_ts(v: Option<f64>, now: i64) -> i64 {
  let Some(v) = v else { return now };
  if v <= 0.0 {
    return now;
  }
  if v < 10_000_000_000.0 {
    // 秒级 epoch
    (v * 1000.0) as i64
  } else if v < 100_000_000_000.0 {
    // 毫秒级 epoch
    v as i64
  } else {
    now
  }
}

/// 解析 Ditto（表 `Main`，正文 `mText`，时间 `lDate`）。
fn parse_ditto(conn: &Connection) -> Result<Vec<RawRow>, String> {
  let mut stmt = conn
    .prepare("SELECT * FROM Main")
    .map_err(|e| e.to_string())?;
  let names: Vec<String> = stmt
    .column_names()
    .iter()
    .map(|s| s.to_string())
    .collect();

  let text_col = pick_col(&names, &["mText", "text", "title", "QuickPasteText"])
    .cloned();
  let date_col = pick_col(&names, &["lDate", "date", "lastPasteDate"]).cloned();
  let app_col = pick_col(&names, &["application", "applicationName", "app"])
    .cloned();
  let html_col = pick_col(&names, &["html", "htmlContent"]).cloned();

  let Some(text_col) = text_col else {
    return Err("Ditto 库中未找到正文列（mText）".to_string());
  };

  let now = models::now_millis();
  let rows = stmt
    .query_map([], |row| {
      let text = row_text(row, &text_col);
      let ts = date_col
        .as_deref()
        .and_then(|c| row_number(row, c))
        .map(|v| normalize_ts(Some(v), now))
        .unwrap_or(now);
      let source_app = app_col.as_deref().map(|c| row_text(row, c)).unwrap_or_default();
      let html = html_col
        .as_deref()
        .map(|c| row_text(row, c))
        .filter(|h| !h.is_empty());
      Ok(RawRow {
        text,
        ts,
        source_app,
        html,
      })
    })
    .map_err(|e| e.to_string())?;

  let mut out = Vec::new();
  for r in rows {
    out.push(r.map_err(|e| e.to_string())?);
  }
  Ok(out)
}

/// 解析 Maccy（SwiftData/Core Data）：容错定位主表与 title/时间列。
fn parse_maccy(conn: &Connection, tables: &[String]) -> Result<Vec<RawRow>, String> {
  // 主表：名称含 ITEM 但不含 CONTENT/RELATION；否则取第一张非系统表。
  let main = tables
    .iter()
    .find(|t| {
      let u = t.to_uppercase();
      u.contains("ITEM") && !u.contains("CONTENT") && !u.contains("RELATION")
    })
    .or_else(|| tables.iter().find(|t| !t.starts_with("sqlite_") && !t.starts_with("Z_")))
    .cloned();

  let Some(main) = main else {
    return Err("Maccy 库中未找到历史条目表".to_string());
  };

  let sql = format!("SELECT * FROM \"{main}\"");
  let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
  let names: Vec<String> = stmt
    .column_names()
    .iter()
    .map(|s| s.to_string())
    .collect();

  let text_col = pick_col(&names, &["ztitle", "title", "ztext", "text"]).cloned();
  let date_col = pick_col(
    &names,
    &["zlastcopiedat", "lastcopiedat", "zfirstcopiedat", "firstcopiedat"],
  )
  .cloned();
  let app_col = pick_col(&names, &["zapplication", "application"]).cloned();

  let Some(text_col) = text_col else {
    return Err("Maccy 库中未找到正文列（title/text）".to_string());
  };

  let now = models::now_millis();
  let rows = stmt
    .query_map([], |row| {
      let text = row_text(row, &text_col);
      let ts = date_col
        .as_deref()
        .and_then(|c| row_number(row, c))
        .map(|v| normalize_ts(Some(v), now))
        .unwrap_or(now);
      let source_app = app_col.as_deref().map(|c| row_text(row, c)).unwrap_or_default();
      Ok(RawRow {
        text,
        ts,
        source_app,
        html: None,
      })
    })
    .map_err(|e| e.to_string())?;

  let mut out = Vec::new();
  for r in rows {
    out.push(r.map_err(|e| e.to_string())?);
  }
  Ok(out)
}

/// 只读打开源历史库并导入到本地库；返回导入统计。
pub fn import_file(path: &str, state: &Arc<AppState>) -> Result<ImportResult, String> {
  let p = Path::new(path);
  if !p.exists() {
    return Err("源文件不存在".to_string());
  }

  let conn = Connection::open_with_flags(
    path,
    rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
  )
  .map_err(|e| format!("打开历史库失败：{e}"))?;

  let tables = list_tables(&conn)?;
  let source = if tables.iter().any(|t| t.eq_ignore_ascii_case("Main")) {
    "ditto"
  } else if tables.iter().any(|t| t.to_uppercase().contains("ITEM")) {
    "maccy"
  } else {
    "unknown"
  };

  let raw = match source {
    "ditto" => parse_ditto(&conn)?,
    "maccy" => parse_maccy(&conn, &tables)?,
    _ => return Err("不识别的历史库格式（仅支持 Ditto / Maccy SQLite）".to_string()),
  };

  let db_conn = state.db.lock().unwrap();
  let mut imported = 0i64;
  let mut skipped_empty = 0i64;
  let mut skipped_dup = 0i64;
  let mut skipped_failed = 0i64;

  for row in raw {
    let trimmed = row.text.trim().to_string();
    if trimmed.is_empty() {
      skipped_empty += 1;
      continue;
    }
    let ctype = classify::classify(&trimmed).to_string();
    // 加密开启时库内为密文，跳过失效的库内查重。
    if !crypto::entries_encryption_enabled()
      && db::exists(&db_conn, &ctype, &trimmed).unwrap_or(false)
    {
      skipped_dup += 1;
      continue;
    }
    let preview = classify::preview(&trimmed, 120);
    let entry = ClipboardEntry {
      id: 0,
      content_type: ctype,
      content: trimmed,
      html_content: row.html,
      source_app: row.source_app,
      source_app_path: None,
      thumbnail: None,
      timestamp: row.ts,
      created_at: row.ts,
      last_used_at: 0,
      sort_at: row.ts,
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
      device_id: String::new(),
      device_name: String::new(),
      file_refs: Vec::new(),
    };
    match db::insert_entry(&db_conn, &entry) {
      Ok(_) => imported += 1,
      Err(_) => skipped_failed += 1,
    }
  }

  let skipped = skipped_empty + skipped_dup + skipped_failed;
  Ok(ImportResult {
    source: source.to_string(),
    total: (imported + skipped) as i64,
    imported,
    skipped,
    skipped_empty,
    skipped_dup,
    skipped_failed,
  })
}
