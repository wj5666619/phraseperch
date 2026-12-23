use crate::classify;
use crate::cleanup_policy;
use crate::crypto;
use crate::db;
use crate::models::{self, ClipboardEntry, Settings};
use crate::process;
use crate::state::AppState;
use crate::win_clipboard;
use arboard::Clipboard;
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

pub fn spawn_collector(app: AppHandle, state: Arc<AppState>) {
    std::thread::spawn(move || loop {
        collect_once(&app, &state);
        std::thread::sleep(Duration::from_millis(500));
    });
}

/// 本机主动写入剪贴板后的抑制截止时间（毫秒时间戳）。
/// 程序自己把条目写进剪贴板（复制文本 / 复制图片 / 局域网收到的内容）时，
/// 轮询采集会立刻把同一份内容再记一条——图片尤其明显：列表里多出一张
/// 标着「图片」的大图。写入前打一个抑制窗口，把这次自写回环挡掉。
static SUPPRESS_UNTIL: AtomicU64 = AtomicU64::new(0);

/// 抑制接下来 `ms` 毫秒内的剪贴板采集（用于本机自写剪贴板）。
pub fn suppress_for(ms: u64) {
    let until = models::now_millis().max(0) as u64 + ms;
    SUPPRESS_UNTIL.fetch_max(until, Ordering::Relaxed);
}

fn suppressed() -> bool {
    (models::now_millis().max(0) as u64) < SUPPRESS_UNTIL.load(Ordering::Relaxed)
}

/// 判断路径是否落在本程序自己的数据目录里（transfers / images / thumbs 等）。
/// 这些目录里的文件已经以「文件」条目入过库，被复制到剪贴板后不应再生成
/// 一条「图片」条目。
fn inside_own_dir(state: &Arc<AppState>, path: &str) -> bool {
    let trimmed = path.trim().trim_matches('"');
    if trimmed.is_empty() {
        return false;
    }
    // Windows 路径大小写不敏感，统一转小写后做前缀比较。
    let base = state.data_dir.to_string_lossy().replace('/', "\\").to_lowercase();
    let target = trimmed.replace('/', "\\").to_lowercase();
    target.starts_with(&base)
}

const MEMORY_MAX: usize = 200;

/// 顺序粘贴队列常驻上限：超出后丢弃最旧条目，避免长期连续入队导致内存堆积。
pub(crate) const QUEUE_MAX: usize = 200;

/// 生成条目内容快照指纹，用于判断剪贴板内容是否未发生变化。
fn snapshot_key(entry: &ClipboardEntry) -> String {
    match entry.content_type.as_str() {
        "image" => format!("image:{}", entry.content),
        "file" | "video" => format!("file:{}", entry.content),
        _ => format!("text:{}:{}", entry.content_type, entry.content),
    }
}

/// 记录当前采集快照；若与上一次相同返回 `false`（内容未变化，应跳过重复入库）。
/// 该守卫与去重开关解耦：静止剪贴板不会因 500ms 轮询被反复插入。
fn mark_snapshot(state: &AppState, key: &str) -> bool {
    let mut last = state.last_snapshot.lock().unwrap();
    match last.as_deref() {
        Some(prev) if prev == key => false,
        _ => {
            *last = Some(key.to_string());
            true
        }
    }
}

pub(crate) fn push_entry(
    app: &AppHandle,
    state: &Arc<AppState>,
    mut entry: ClipboardEntry,
    sensitive: bool,
) {
    let s = state.settings.lock().unwrap().clone();

    // 来源设备标记：本机采集条目写入本机设备标识；跨端并入不经此入口
    if entry.device_id.is_empty() {
        entry.device_id = s.device_id.clone();
    }
    if entry.device_name.is_empty() {
        entry.device_name = s.device_name.clone();
    }

    // 持久化关闭：新条目仅驻留会话内存，不落盘。
    if !s.persistent {
        let dup = {
            let mem = state.memory_entries.lock().unwrap();
            mem.iter()
                .any(|e| e.content_type == entry.content_type && e.content == entry.content)
        };
        if s.deduplicate && dup {
            return;
        }
        {
            let mut mem = state.memory_entries.lock().unwrap();
            entry.id = -((mem.len() + 1) as i64);
            mem.insert(0, entry.clone());
            if mem.len() > MEMORY_MAX {
                mem.pop();
            }
        }
        if s.sequential_mode {
            {
                let mut queue = state.queue.lock().unwrap();
                if !queue.iter().any(|x| x.id == entry.id) {
                    queue.push(entry.clone());
                    if queue.len() > QUEUE_MAX {
                        queue.remove(0);
                    }
                }
            }
            let snapshot = state.queue.lock().unwrap().clone();
            let _ = app.emit("queue-changed", &snapshot);
        }
        let _ = app.emit("entry-added", &entry);
        return;
    }

    let conn = state.db.lock().unwrap();

    // 去重开关开启：数据库查重，避免重启后重复入库相同内容；关闭则允许重复入库。
    // 加密开启时库内为密文，无法明文比对，跳过库内查重，仅靠内存 recent 去重。
    if s.deduplicate
        && !crypto::entries_encryption_enabled()
        && db::exists(&conn, &entry.content_type, &entry.content).unwrap_or(false)
    {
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
    // 敏感条目自动过期：命中脱敏规则的内容按设置时长登记到期时间。
    // 脱敏只作用于文本，登记了 TTL 的条目没有关联磁盘文件，到期直接删行即可。
    if sensitive && s.ttl_enabled {
        let ttl_ms = s.ttl_hours.clamp(1, 720) * 60 * 60 * 1000;
        let _ = db::set_ttl(&conn, id, now + ttl_ms);
    }
    let _ = db::purge_ttl(&conn, now);
    drop(conn);

    // 图片：后台识别文字进索引，让截图里的内容也能被关键词搜到。
    // 条目加密开启时跳过 —— 明文 OCR 文本落库会绕过加密的意义。
    if entry.content_type == "image"
        && s.ocr_enabled
        && !crypto::entries_encryption_enabled()
        && !entry.content.is_empty()
    {
        crate::ocr::enqueue(app.clone(), Arc::clone(state), entry.id, entry.content.clone());
    }

    // 顺序模式：新采集条目自动加入粘贴队列（去重）
    if s.sequential_mode {
        {
            let mut queue = state.queue.lock().unwrap();
            if !queue.iter().any(|x| x.id == entry.id) {
                queue.push(entry.clone());
                if queue.len() > QUEUE_MAX {
                    queue.remove(0);
                }
            }
        }
        let snapshot = state.queue.lock().unwrap().clone();
        let _ = app.emit("queue-changed", &snapshot);
    }

    let _ = app.emit("entry-added", &entry);
}

const THUMBNAIL_LONG_EDGE: u32 = 256;

/// 判断文件扩展名是否属于常见视频格式。
fn video_extension(name: &str) -> bool {
    let ext = std::path::Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    matches!(
        ext.as_str(),
        "mp4" | "mov" | "avi" | "mkv" | "webm" | "mpeg" | "mpg" | "flv" | "wmv"
            | "m4v" | "ts" | "3gp" | "ogv" | "rmvb"
    )
}

/// 判断文件扩展名是否属于常见图片格式（单文件复制时归为 image）。
fn image_extension(name: &str) -> bool {
    let ext = std::path::Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "bmp" | "gif" | "webp")
}

/// 计算图片内容指纹（宽 + 高 + 原始 RGBA 字节的 SHA-256），用于同图去重与稳定落盘命名。
fn image_fingerprint(bytes: &[u8], width: u32, height: u32) -> String {
    let mut hasher = Sha256::new();
    hasher.update(width.to_le_bytes());
    hasher.update(height.to_le_bytes());
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(32);
    for b in digest.iter().take(16) {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

fn save_image(
    state: &Arc<AppState>,
    bytes: Vec<u8>,
    width: u32,
    height: u32,
    source: String,
    source_path: Option<String>,
) -> Option<ClipboardEntry> {
    // 先算指纹，保证同一张图落盘路径稳定，便于入库查重命中。
    let fingerprint = image_fingerprint(&bytes, width, height);
    let rgba = image::RgbaImage::from_raw(width, height, bytes)?;
    let img = image::DynamicImage::ImageRgba8(rgba);

    let images_dir = state.data_dir.join("images");
    std::fs::create_dir_all(&images_dir).ok()?;
    let path = images_dir.join(format!("{fingerprint}.png"));
    // 同指纹即同图：已存在则复用，避免重复落盘。
    if !path.exists() {
        img.save(&path).ok()?;
    }

    // 长边超限才生成缩略图，避免小图重复落盘
    let mut thumbnail: Option<String> = None;
    if img.width().max(img.height()) > THUMBNAIL_LONG_EDGE {
        let thumbs_dir = state.data_dir.join("thumbs");
        std::fs::create_dir_all(&thumbs_dir).ok();
        let thumb_path = thumbs_dir.join(format!("{fingerprint}.png"));
        if thumb_path.exists() {
            thumbnail = Some(thumb_path.to_string_lossy().into_owned());
        } else {
            let ratio = THUMBNAIL_LONG_EDGE as f32 / img.width().max(img.height()) as f32;
            let tw = (img.width() as f32 * ratio).round() as u32;
            let th = (img.height() as f32 * ratio).round() as u32;
            let thumb = img.resize(tw, th, image::imageops::FilterType::Lanczos3);
            if thumb.save(&thumb_path).is_ok() {
                thumbnail = Some(thumb_path.to_string_lossy().into_owned());
            }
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
    })
}

/// 综合简易忽略名单与结构化策略，判断当前来源在该内容类型下是否应跳过采集。
fn app_ignored(
    settings: &Settings,
    proc_norm: Option<&str>,
    source: &str,
    source_path: Option<&str>,
    content_type: &str,
) -> bool {
    // 旧版简易忽略名单：命中后对所有类型生效
    if let Some(n) = proc_norm {
        if settings
            .ignore_apps
            .iter()
            .any(|a| process::normalize_process_name(a) == n)
        {
            return true;
        }
    }
    cleanup_policy::should_ignore(
        &settings.app_cleanup_policies,
        source,
        source_path,
        content_type,
    )
}

fn collect_once(app: &AppHandle, state: &Arc<AppState>) {
    // 刚由本程序写入剪贴板：跳过这一轮，避免把自写内容当成新条目再记一次。
    if suppressed() {
        return;
    }
    let settings = state.settings.lock().unwrap().clone();

    // 前台进程名与全路径（用于记录来源、来源图标与按应用忽略）
    let (proc_name, proc_path) = process::foreground_process()
        .map(|(n, p)| (Some(n), Some(p)))
        .unwrap_or((None, None));
    let proc_norm = proc_name.as_ref().map(|n| process::normalize_process_name(n));
    let source = proc_name.unwrap_or_default();

    // 原生剪贴板：文件列表 + HTML Format 快照（arboard 取不到这两类）
    let cap = win_clipboard::capture();

    // 文件列表优先入库
    if let Some(c) = cap.as_ref() {
        if !c.files.is_empty() {
            // 采集文件开关关闭：忽略文件路径条目，不入库
            if !settings.capture_files {
                return;
            }
            let files = c.files.clone();
            // 自己数据目录里的文件（局域网收到的 transfers、图片缓存 images 等）
            // 已经是列表里的条目，被复制后不再重复入库成「图片」条目。
            if files.iter().any(|f| inside_own_dir(state, f)) {
                return;
            }
            let ctype_file = if files.len() == 1 && image_extension(&files[0]) {
                "image"
            } else if video_extension(&files[0]) {
                "video"
            } else {
                "file"
            };
            if app_ignored(
                &settings,
                proc_norm.as_deref(),
                &source,
                proc_path.as_deref(),
                ctype_file,
            ) {
                return;
            }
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
                content_type: ctype_file.to_string(),
                content: files.join("\n"),
                html_content: if settings.capture_rich_text { c.html.clone() } else { None },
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
                is_external: true,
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
            if !mark_snapshot(state, &snapshot_key(&entry)) {
                return;
            }
            push_entry(app, state, entry, false);
            return;
        }
    }

    let mut clipboard = match Clipboard::new() {
        Ok(c) => c,
        Err(_) => return,
    };

    // 图片优先采集
    if let Ok(img) = clipboard.get_image() {
        if app_ignored(
            &settings,
            proc_norm.as_deref(),
            &source,
            proc_path.as_deref(),
            "image",
        ) {
            return;
        }
        if let Some(entry) = save_image(
            state,
            img.bytes.into_owned(),
            img.width as u32,
            img.height as u32,
            source.clone(),
            proc_path.clone(),
        ) {
            // 同一张图（同指纹落盘路径）已经在库里就不再记第二条，
            // 避免复制图片时列表里堆出重复的「图片」条目。
            let dup = {
                let conn = state.db.lock().unwrap();
                db::exists(&conn, "image", &entry.content).unwrap_or(false)
            };
            if dup {
                return;
            }
            if !mark_snapshot(state, &snapshot_key(&entry)) {
                return;
            }
            push_entry(app, state, entry, false);
            return;
        }
    }

    if let Ok(text) = clipboard.get_text() {
        let trimmed = text.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        let ctype = classify::classify(&trimmed).to_string();
        if app_ignored(
            &settings,
            proc_norm.as_deref(),
            &source,
            proc_path.as_deref(),
            &ctype,
        ) {
            return;
        }
        let now = models::now_millis();
        let key = format!("{ctype}:{trimmed}");

        if settings.deduplicate {
            let recent = state.recent.lock().unwrap();
            if recent.iter().any(|r| r == &key) {
                return;
            }
        }

        let mut customs = settings.custom_mask_patterns.clone();
        customs.append(&mut cleanup_policy::cleanup_rules(
            &settings.app_cleanup_policies,
            &source,
            proc_path.as_deref(),
            &ctype,
        ));
        let preview_raw = if settings.privacy_protection {
            classify::mask_sensitive(
                &trimmed,
                settings.mask_phone,
                settings.mask_email,
                settings.mask_id_card,
                settings.mask_url,
                settings.mask_secret,
                settings.mask_password,
                settings.mask_prefix_visible,
                settings.mask_suffix_visible,
                settings.mask_email_domain,
                &customs,
            )
        } else {
            trimmed.clone()
        };
        let preview = classify::preview(&preview_raw, 120);
        // 内容被脱敏改写 = 命中了手机号/证件/密钥/自定义正则等敏感规则
        let sensitive = settings.privacy_protection && preview_raw != trimmed;

        let entry = ClipboardEntry {
            id: 0,
            content_type: ctype,
            content: trimmed,
            html_content: if settings.capture_rich_text { cap.as_ref().and_then(|c| c.html.clone()) } else { None },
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
        if !mark_snapshot(state, &snapshot_key(&entry)) {
            return;
        }
        push_entry(app, state, entry, sensitive);
    }
}
