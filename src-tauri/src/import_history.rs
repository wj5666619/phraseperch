//! 第三方剪贴板历史只读导入：Ditto（Windows，SQLite `Main` 表）与 Maccy（macOS，SwiftData/Core Data 容错探测）。
//! 全程以只读方式打开源库，不写入、不修改原始数据库；导入条目经分类、预览生成后与本地库查重入列。

use crate::classify;
use crate::crypto;
use crate::db;
use crate::models::{self, ClipboardEntry};
use crate::state::AppState;
use rusqlite::Connection;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use tauri::{AppHandle, Emitter};

/// 导入进度事件载荷：done 已处理条数，total 源库条目总数。
#[derive(serde::Serialize, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub struct ImportProgress {
  pub done: i64,
  pub total: i64,
}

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

/// Core Data 参考日期起点（2001-01-01 00:00:00 UTC），秒数偏移。
const CORE_DATA_REFERENCE_SECONDS: f64 = 978_307_200.0;
const MACCY_TEXT_TYPES: &[&str] = &[
  "public.utf8-plain-text",
  "public.plain-text",
  "nsstringpboardtype",
];
const MACCY_HTML_TYPES: &[&str] = &["public.html", "nshtmlpboardtype"];

/// Maccy/Core Data 时间归一：< 1e9 视为 2001 参考日期秒，1e9–1e10 为 epoch 秒，
/// 1e10–1e12 为 epoch 毫秒；无法识别退回当前时间。
fn normalize_maccy_ts(v: Option<f64>, now: i64) -> i64 {
  let Some(v) = v else { return now };
  if v <= 0.0 {
    return now;
  }
  let secs = if v < 1_000_000_000.0 {
    v + CORE_DATA_REFERENCE_SECONDS
  } else if v < 10_000_000_000.0 {
    v
  } else if v < 100_000_000_000.0 {
    return v as i64;
  } else {
    return now;
  };
  (secs * 1_000.0)
    .round()
    .clamp(0.0, i64::MAX as f64) as i64
}

/// 解码 Maccy 内容字节：识别 UTF-16 LE/BE BOM、UTF-8 BOM，去除尾部 NUL。
fn decode_maccy_text(bytes: &[u8]) -> String {
  let out = if bytes.starts_with(&[0xff, 0xfe]) {
    let units = bytes[2..]
      .chunks_exact(2)
      .map(|c| u16::from_le_bytes([c[0], c[1]]))
      .collect::<Vec<_>>();
    String::from_utf16(&units).unwrap_or_default()
  } else if bytes.starts_with(&[0xfe, 0xff]) {
    let units = bytes[2..]
      .chunks_exact(2)
      .map(|c| u16::from_be_bytes([c[0], c[1]]))
      .collect::<Vec<_>>();
    String::from_utf16(&units).unwrap_or_default()
  } else {
    let b = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
    String::from_utf8_lossy(b).into_owned()
  };
  out.trim_end_matches('\0').trim().to_string()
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

/// 解析 Maccy（SwiftData/Core Data）：主表条目 + 内容关系表 join，优先取纯文本正文，
/// HTML 快照独立保存；旧结构无内容表时回退主表 title 列。
fn parse_maccy(conn: &Connection, tables: &[String]) -> Result<Vec<RawRow>, String> {
  let main = tables
    .iter()
    .find(|t| {
      let u = t.to_uppercase();
      u.contains("ITEM") && !u.contains("CONTENT") && !u.contains("RELATION")
    })
    .or_else(|| {
      tables
        .iter()
        .find(|t| !t.starts_with("sqlite_") && !t.starts_with("Z_"))
    })
    .cloned();

  let Some(main) = main else {
    return Err("Maccy 库中未找到历史条目表".to_string());
  };

  let content_table = tables
    .iter()
    .find(|t| {
      let u = t.to_uppercase();
      (u.contains("CONTENT") || u.contains("RELATION")) && **t != main
    })
    .cloned();

  let main_sql = format!("SELECT * FROM \"{main}\"");
  let mut stmt = conn.prepare(&main_sql).map_err(|e| e.to_string())?;
  let main_names: Vec<String> = stmt
    .column_names()
    .iter()
    .map(|s| s.to_string())
    .collect();
  let main_lower: Vec<String> = main_names
    .iter()
    .map(|n| n.to_ascii_lowercase())
    .collect();
  let main_col = |cands: &[&str]| {
    main_lower
      .iter()
      .position(|l| cands.iter().any(|c| l == *c))
  };

  let pk_col = main_col(&["z_pk", "zpk", "pk"]);
  let date_col = main_col(&[
    "zfirstcopiedat",
    "zlastcopiedat",
    "zcopiedat",
    "ztimestamp",
    "lastcopiedat",
    "firstcopiedat",
  ]);
  let app_col = main_col(&["zapplication", "application"]);
  let title_col = main_col(&["ztitle", "title", "ztext", "text"]);

  // 内容关系表按外键聚合：item_id -> [(类型, 字节)]
  let mut content_map: HashMap<i64, Vec<(String, Vec<u8>)>> = HashMap::new();
  if let Some(ct) = content_table.as_ref() {
    let c_sql = format!("SELECT * FROM \"{ct}\"");
    let mut cstmt = conn.prepare(&c_sql).map_err(|e| e.to_string())?;
    let cnames: Vec<String> = cstmt
      .column_names()
      .iter()
      .map(|s| s.to_string())
      .collect();
    let clower: Vec<String> = cnames.iter().map(|n| n.to_ascii_lowercase()).collect();
    let ccol = |cands: &[&str]| {
      clower.iter().position(|l| cands.iter().any(|c| l == *c))
    };
    let fk = ccol(&["zitem", "item", "zitemid"]);
    let ty = ccol(&["ztype", "type", "zcontenttype"]);
    let val = ccol(&["zvalue", "value", "zdata", "data"]);
    if let (Some(fk), Some(val)) = (fk, val) {
      let rows = cstmt
        .query_map([], |row| {
          let pk: i64 = row.get(fk).unwrap_or(0);
          let dtype = ty
            .and_then(|i| row.get::<_, Option<String>>(i).ok().flatten())
            .unwrap_or_default();
          let bytes: Vec<u8> = row
            .get::<_, Option<Vec<u8>>>(val)
            .ok()
            .flatten()
            .or_else(|| {
              row.get::<_, Option<String>>(val)
                .ok()
                .flatten()
                .map(|s| s.into_bytes())
            })
            .unwrap_or_default();
          Ok((pk, dtype, bytes))
        })
        .map_err(|e| e.to_string())?;
      for r in rows {
        let (pk, dtype, bytes) = r.map_err(|e| e.to_string())?;
        content_map.entry(pk).or_default().push((dtype, bytes));
      }
    }
  }

  let now = models::now_millis();
  let rows = stmt
    .query_map([], |row| {
      let pk: i64 = pk_col
        .and_then(|i| row.get(i).ok().flatten())
        .unwrap_or(0);
      let title = title_col
        .and_then(|i| Some(row_text(row, &main_names[i])))
        .unwrap_or_default();
      let source_app = app_col
        .and_then(|i| Some(row_text(row, &main_names[i])))
        .unwrap_or_default();
      let ts = date_col
        .and_then(|i| row_number(row, &main_names[i]))
        .map(|v| normalize_maccy_ts(Some(v), now))
        .unwrap_or(now);

      let mut text = String::new();
      let mut html: Option<String> = None;
      if let Some(contents) = content_map.get(&pk) {
        let plain = contents.iter().find(|(dt, b)| {
          !b.is_empty()
            && MACCY_TEXT_TYPES.contains(&dt.trim().to_ascii_lowercase().as_str())
        });
        let html_row = contents.iter().find(|(dt, b)| {
          !b.is_empty()
            && MACCY_HTML_TYPES.contains(&dt.trim().to_ascii_lowercase().as_str())
        });
        if let Some((_, bytes)) = plain {
          text = decode_maccy_text(bytes);
        }
        if let Some((_, bytes)) = html_row {
          let h = decode_maccy_text(bytes);
          html = (!h.is_empty()).then_some(h);
        }
        if text.is_empty() {
          if let Some((_, bytes)) = contents.iter().find(|(_, b)| !b.is_empty()) {
            text = decode_maccy_text(bytes);
          }
        }
      }
      if text.is_empty() {
        text = title;
      }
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

/// 只读打开源历史库并导入到本地库；返回导入统计。
/// 每处理一条通过 `history-import-progress` 事件回调进度（app 为空时不发事件，便于单测）。
pub fn import_file(
  path: &str,
  state: &Arc<AppState>,
  app: Option<&AppHandle>,
) -> Result<ImportResult, String> {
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
  let total = raw.len() as i64;
  let mut done = 0i64;

  for row in raw {
    done += 1;
    if let Some(a) = app {
      let _ = a.emit(
        "history-import-progress",
        ImportProgress { done, total },
      );
    }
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
      ocr_text: String::new(),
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

#[cfg(test)]
mod tests {
  use super::*;

  fn maccy_schema(conn: &Connection) {
    conn.execute_batch(
      "CREATE TABLE ZHISTORYITEM (
         Z_PK INTEGER PRIMARY KEY,
         ZTITLE TEXT,
         ZAPPLICATION TEXT,
         ZFIRSTCOPIEDAT REAL
       );
       CREATE TABLE ZHISTORYITEMCONTENT (
         Z_PK INTEGER PRIMARY KEY,
         ZITEM INTEGER,
         ZTYPE TEXT,
         ZVALUE BLOB
       );",
    )
    .unwrap();
    conn.execute(
      "INSERT INTO ZHISTORYITEM (Z_PK, ZTITLE, ZAPPLICATION, ZFIRSTCOPIEDAT)
       VALUES (1, '标题回退', 'Maccy', 721692800.125)",
      [],
    ).unwrap();
    conn.execute(
      "INSERT INTO ZHISTORYITEMCONTENT (Z_PK, ZITEM, ZTYPE, ZVALUE)
       VALUES (1, 1, 'public.utf8-plain-text', ?1)",
      ["正文内容".as_bytes().to_vec()],
    ).unwrap();
    conn.execute(
      "INSERT INTO ZHISTORYITEMCONTENT (Z_PK, ZITEM, ZTYPE, ZVALUE)
       VALUES (2, 1, 'public.html', ?1)",
      ["<b>富文本</b>".as_bytes().to_vec()],
    ).unwrap();
  }

  #[test]
  fn maccy_join_takes_plain_text_and_html() {
    let conn = Connection::open_in_memory().unwrap();
    maccy_schema(&conn);
    let tables = list_tables(&conn).unwrap();
    let rows = parse_maccy(&conn, &tables).unwrap();
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(row.text, "正文内容");
    assert_eq!(row.html.as_deref(), Some("<b>富文本</b>"));
    assert_eq!(row.source_app, "Maccy");
    assert_eq!(row.ts, 1_700_000_000_125);
  }

  #[test]
  fn maccy_falls_back_to_title_without_content_table() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(
      "CREATE TABLE ZHISTORYITEM (
         Z_PK INTEGER PRIMARY KEY,
         ZTITLE TEXT,
         ZAPPLICATION TEXT,
         ZFIRSTCOPIEDAT REAL
       );
       INSERT INTO ZHISTORYITEM (Z_PK, ZTITLE, ZAPPLICATION, ZFIRSTCOPIEDAT)
       VALUES (1, '仅标题', 'Maccy', 0);",
    ).unwrap();
    let tables = list_tables(&conn).unwrap();
    let rows = parse_maccy(&conn, &tables).unwrap();
    assert_eq!(rows[0].text, "仅标题");
    assert!(rows[0].html.is_none());
  }
}
