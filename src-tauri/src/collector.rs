use crate::classify;
use crate::db;
use crate::models::{self, ClipboardEntry};
use crate::process;
use crate::state::AppState;
use crate::win_clipboard;
use arboard::Clipboard;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

pub fn spawn_collector(app: AppHandle, state: Arc<AppState>) {
    std::thread::spawn(move || loop {
        collect_once(&app, &state);
        std::thread::sleep(Duration::from_millis(500));
    });
}

fn push_entry(app: &AppHandle, state: &Arc<AppState>, mut entry: ClipboardEntry) {
    let conn = state.db.lock().unwrap();

    // 数据库查重，避免重启后重复入库相同文本
    if db::exists(&conn, &entry.content_type, &entry.content).unwrap_or(false) {
        return;
    }

    let id = match db::insert_entry(&conn, &entry) {
        Ok(id) => id,
        Err(_) => return,
    };
    entry.id = id;

    let key = format!("{}:{}", entry.content_type, entry.content);
    let mut recent = state.recent.lock().unwrap();
    recent.push(key);
    if recent.len() > 30 {
        recent.remove(0);
    }
    drop(recent);

    let s = state.settings.lock().unwrap().clone();
    if s.persistent_limit_enabled {
        let _ = db::prune(&conn, s.persistent_limit);
    }
    let now = models::now_millis();
    let _ = db::prune_expired(&conn, s.cleanup_days, now);
    drop(conn);

    let _ = app.emit("entry-added", &entry);
}

const THUMBNAIL_LONG_EDGE: u32 = 256;

fn save_image(
    state: &Arc<AppState>,
    bytes: Vec<u8>,
    width: u32,
    height: u32,
    source: String,
    source_path: Option<String>,
) -> Option<ClipboardEntry> {
    let rgba = image::RgbaImage::from_raw(width, height, bytes)?;
    let img = image::DynamicImage::ImageRgba8(rgba);

    let images_dir = state.data_dir.join("images");
    std::fs::create_dir_all(&images_dir).ok()?;
    let uuid = uuid::Uuid::new_v4();
    let path = images_dir.join(format!("{uuid}.png"));
    img.save(&path).ok()?;

    // 长边超限才生成缩略图，避免小图重复落盘
    let mut thumbnail: Option<String> = None;
    if img.width().max(img.height()) > THUMBNAIL_LONG_EDGE {
        let thumbs_dir = state.data_dir.join("thumbs");
        std::fs::create_dir_all(&thumbs_dir).ok();
        let ratio = THUMBNAIL_LONG_EDGE as f32 / img.width().max(img.height()) as f32;
        let tw = (img.width() as f32 * ratio).round() as u32;
        let th = (img.height() as f32 * ratio).round() as u32;
        let thumb = img.resize(tw, th, image::imageops::FilterType::Lanczos3);
        let thumb_path = thumbs_dir.join(format!("{uuid}.png"));
        if thumb.save(&thumb_path).is_ok() {
            thumbnail = Some(thumb_path.to_string_lossy().into_owned());
        }
    }

    let now = crate::models::now_millis();
    Some(ClipboardEntry {
        id: 0,
        content_type: "image".to_string(),
        content: path.to_string_lossy().into_owned(),
        html_content: None,
        source_app: source,
        source_app_path: source_path,
        thumbnail,
        timestamp: now,
        created_at: now,
        last_used_at: 0,
        sort_at: now,
        preview: "图片".to_string(),
        is_pinned: false,
        is_favorite: false,
        tags: vec![],
        note: String::new(),
        use_count: 0,
    })
}

fn collect_once(app: &AppHandle, state: &Arc<AppState>) {
    let settings = state.settings.lock().unwrap().clone();

    // 前台进程名与全路径（用于记录来源、来源图标与按应用忽略）
    let (proc_name, proc_path) = process::foreground_process()
        .map(|(n, p)| (Some(n), Some(p)))
        .unwrap_or((None, None));
    let proc_norm = proc_name.as_ref().map(|n| process::normalize_process_name(n));
    let ignored = proc_norm
        .as_ref()
        .map(|n| {
            settings
                .ignore_apps
                .iter()
                .any(|a| process::normalize_process_name(a) == *n)
        })
        .unwrap_or(false);
    if ignored {
        return;
    }
    let source = proc_name.unwrap_or_default();

    // 原生剪贴板：文件列表 + HTML Format 快照（arboard 取不到这两类）
    let cap = win_clipboard::capture();

    // 文件列表优先入库
    if let Some(c) = cap.as_ref() {
        if !c.files.is_empty() {
            let files = c.files.clone();
            let now = models::now_millis();
            let first = std::path::Path::new(&files[0]);
            let fname = first
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(&files[0]);
            let preview = if files.len() == 1 {
                fname.to_string()
            } else {
                format!("{fname} 等 {} 项", files.len())
            };
            let entry = ClipboardEntry {
                id: 0,
                content_type: "file".to_string(),
                content: files.join("\n"),
                html_content: c.html.clone(),
                source_app: source,
                source_app_path: proc_path,
                thumbnail: None,
                timestamp: now,
                created_at: now,
                last_used_at: 0,
                sort_at: now,
                preview,
                is_pinned: false,
                is_favorite: false,
                tags: vec![],
                note: String::new(),
                use_count: 0,
            };
            push_entry(app, state, entry);
            return;
        }
    }

    let mut clipboard = match Clipboard::new() {
        Ok(c) => c,
        Err(_) => return,
    };

    // 图片优先采集
    if let Ok(img) = clipboard.get_image() {
        if let Some(entry) = save_image(
            state,
            img.bytes.into_owned(),
            img.width as u32,
            img.height as u32,
            source.clone(),
            proc_path.clone(),
        ) {
            push_entry(app, state, entry);
            return;
        }
    }

    if let Ok(text) = clipboard.get_text() {
        let trimmed = text.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        let ctype = classify::classify(&trimmed).to_string();
        let now = models::now_millis();
        let key = format!("{ctype}:{trimmed}");

        {
            let recent = state.recent.lock().unwrap();
            if recent.iter().any(|r| r == &key) {
                return;
            }
        }

        let preview_raw = if settings.privacy_protection {
            classify::mask_sensitive(&trimmed)
        } else {
            trimmed.clone()
        };
        let preview = classify::preview(&preview_raw, 120);

        let entry = ClipboardEntry {
            id: 0,
            content_type: ctype,
            content: trimmed,
            html_content: cap.as_ref().and_then(|c| c.html.clone()),
            source_app: source,
            source_app_path: proc_path,
            thumbnail: None,
            timestamp: now,
            created_at: now,
            last_used_at: 0,
            sort_at: now,
            preview,
            is_pinned: false,
            is_favorite: false,
            tags: vec![],
            note: String::new(),
            use_count: 0,
        };
        push_entry(app, state, entry);
    }
}
