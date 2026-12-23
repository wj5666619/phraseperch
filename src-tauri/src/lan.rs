//! 局域网互传通道（③-2 首版）。
//!
//! 本机启动一个 axum HTTP/WebSocket 服务：同一局域网内的设备可经
//! `POST /send_text` 发送文本、`POST /upload` 上传文件，服务端去重后并入本地剪贴板。
//! 在线设备经 `/ws` 接入并上报名称，服务端维护在线列表。
//!
//! 配对令牌/局域网密钥加密、配置分享二维码、浏览器内嵌页面与批量打包后置④档。

use crate::crypto;
use crate::db;
use crate::lan_seal;
use crate::models::{self, ClipboardEntry};
use crate::state::AppState;
use axum::{
    body::Body,
    extract::{DefaultBodyLimit, Multipart, Path, Query, State as AxumState, WebSocketUpgrade},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use arboard::Clipboard;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::time::Duration;
use std::sync::{Arc, Mutex, OnceLock};
use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;
use tokio::io::AsyncReadExt;
use tokio::net::TcpListener;
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio_util::io::ReaderStream;

const MAX_HISTORY: usize = 500;
const PREVIEW_LEN: usize = 200;

/// 手机浏览器访问页面：`http://本机IP:端口/` 直接打开就能互传，
/// 以前根路径没有路由，手机上只会看到 404。页面为静态单文件，无外部依赖。
const WEB_INDEX: &str = include_str!("lan_web/index.html");


/// 空闲多久（毫秒）无在线设备后自动关闭服务；30 分钟。
/// 以前是 5 分钟，手机锁屏一会儿再打开就连不上，容易被当成「坏了」。
const IDLE_CLOSE_MS: i64 = 30 * 60 * 1000;
/// 单个请求体上限（字节）：手机拍一张照片就可能 5–8 MB，
/// axum 默认 2 MB 会让 `/upload` 直接 400。分片接口按 1.5 MB 切片，留足余量即可。
const MAX_BODY_BYTES: usize = 1024 * 1024 * 1024;
/// 网页会话存活窗口（毫秒）：这段时间内有访问就算「在线」，只是让界面别老显示 0。
const WEB_TTL_MS: i64 = 60_000;

static ACTIVE: AtomicBool = AtomicBool::new(false);
static PORT: AtomicI32 = AtomicI32::new(0);
static ONLINE: OnceLock<Mutex<HashMap<String, DeviceInfo>>> = OnceLock::new();
static HISTORY: OnceLock<Mutex<Vec<LanMessage>>> = OnceLock::new();
static NEXT_ID: AtomicU64 = AtomicU64::new(1);
/// 最近一次活动（接入 / 收发消息）的毫秒时间戳。
static LAST_ACTIVE: AtomicU64 = AtomicU64::new(0);
static SERVER: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);
static WATCHDOG: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);
static SHUTDOWN: Mutex<Option<watch::Sender<bool>>> = Mutex::new(None);

/// 设备发现用的 UDP 广播端口（与 HTTP 业务端口解耦，改端口不影响发现）。
const DISCOVERY_PORT: u16 = 48620;
/// 广播间隔（秒）与对端存活窗口（毫秒）：12 秒没再听到广播就当作离线。
const BEACON_EVERY_SECS: u64 = 3;
const PEER_TTL_MS: i64 = 12_000;
/// 自助配对窗口：点一次给 2 分钟，过期立即失效。
const PAIR_WINDOW_MS: i64 = 120_000;

/// 发现到的同网段设备（广播里只有名称/地址/版本，不含令牌）。
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct LanPeer {
    pub id: String,
    pub name: String,
    pub ip: String,
    pub port: i32,
    pub version: String,
    /// `ip:port`，可直接填进「目标设备地址」
    pub host: String,
    /// 完整地址 `http://ip:port`
    pub address: String,
    pub last_seen: i64,
}

#[derive(Serialize)]
struct Beacon {
    app: &'static str,
    id: String,
    name: String,
    port: i32,
    ip: String,
    ver: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PairReply {
    token: String,
    device_id: String,
    device_name: String,
}

static PEERS: OnceLock<Mutex<HashMap<String, LanPeer>>> = OnceLock::new();
static DISCOVERY: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);

fn peers() -> &'static Mutex<HashMap<String, LanPeer>> {
    PEERS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 在途分片上传的文件名集合（到齐判定以 part 文件存在性为准，此处仅作在途标记）。
static CHUNKS: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

fn chunks() -> &'static Mutex<HashSet<String>> {
    CHUNKS.get_or_init(|| Mutex::new(HashSet::new()))
}

/// 分片临时目录（按文件名隔离），落在 transfers/chunks 下。
fn chunk_dir(state: &Arc<AppState>, file_name: &str) -> PathBuf {
    state
        .data_dir
        .join("transfers")
        .join("chunks")
        .join(sanitize_name(file_name))
}

fn online_map() -> &'static Mutex<HashMap<String, DeviceInfo>> {
    ONLINE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 手机网页会话：浏览器不会开 WebSocket，单独记一份「最近 N 秒访问过的网页」，
/// 既让「在线设备」不再是 0，也让空闲自动关闭不会在页面正在用时把服务关掉。
static WEB_SESS: OnceLock<Mutex<HashMap<String, DeviceInfo>>> = OnceLock::new();

fn web_sessions() -> &'static Mutex<HashMap<String, DeviceInfo>> {
    WEB_SESS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 登记一次网页访问，并顺手清掉过期的会话。
fn mark_web_session(cid: &str) {
    let key = if cid.trim().is_empty() { "web".to_string() } else { cid.trim().to_string() };
    let ts = now();
    let mut map = web_sessions().lock_ok();
    map.retain(|_, d| ts - d.last_seen <= WEB_TTL_MS);
    map.insert(
        format!("web:{key}"),
        DeviceInfo {
            id: format!("web:{key}"),
            name: "手机网页".to_string(),
            last_seen: ts,
        },
    );
}

/// 当前仍在访问的网页数量（顺带清过期会话）。
fn web_session_count() -> usize {
    let ts = now();
    let mut map = web_sessions().lock_ok();
    map.retain(|_, d| ts - d.last_seen <= WEB_TTL_MS);
    map.len()
}

fn history() -> &'static Mutex<Vec<LanMessage>> {
    HISTORY.get_or_init(|| Mutex::new(Vec::new()))
}

/// 取锁时容忍中毒：某次处理若发生 panic，局域网通道仍可继续使用，不会连环崩溃。
trait MutexExt<T> {
    fn lock_ok(&self) -> std::sync::MutexGuard<'_, T>;
}

impl<T> MutexExt<T> for Mutex<T> {
    fn lock_ok(&self) -> std::sync::MutexGuard<'_, T> {
        self.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// 刷新最近活动时间戳（接入 / 收发消息时调用）。
fn touch_active() {
    LAST_ACTIVE.store(now() as u64, Ordering::Relaxed);
}

/// 注入 axum 路由的共享上下文。
#[derive(Clone)]
struct LanCtx {
    state: Arc<AppState>,
    app: AppHandle,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceInfo {
    pub id: String,
    pub name: String,
    pub last_seen: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LanMessage {
    pub id: u64,
    pub direction: String,
    pub msg_type: String,
    pub content: String,
    pub timestamp: i64,
    pub sender_id: String,
    pub sender_name: String,
    pub file_path: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LanStatus {
    pub enabled: bool,
    pub port: i32,
    pub ip: String,
    pub online: usize,
    pub save_dir: String,
    /// 本机配对令牌（入站校验口令）
    pub token: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextPayload {
    #[serde(default)]
    pub sender_id: String,
    #[serde(default)]
    pub sender_name: String,
    pub content: String,
}

fn now() -> i64 {
    models::now_millis()
}

fn push_history(msg: LanMessage) {
    let mut guard = history().lock_ok();
    guard.push(msg);
    if guard.len() > MAX_HISTORY {
        guard.remove(0);
    }
}

fn next_id() -> u64 {
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}

/// 无依赖取本机局域网 IPv4（UDP 连外部地址但不实际发包）。
fn local_ip() -> String {
    let socket = match std::net::UdpSocket::bind("0.0.0.0:0") {
        Ok(s) => s,
        Err(_) => return String::new(),
    };
    match socket.connect("8.8.8.8:80") {
        Ok(_) => socket
            .local_addr()
            .map(|a| a.ip().to_string())
            .unwrap_or_default(),
        Err(_) => String::new(),
    }
}

/// 历史存量修正：早前手机传进来的哈希名文件（`ffeb3abe….webp`）在列表里仍是一串乱码。
/// 启动时扫一遍保存目录，把这类文件改成可读名，并把以它为内容的条目路径一并改掉。
/// 只动「名字确实无信息量」的文件，正常文件名一律跳过；改名失败就保留原样，不影响启动。
pub fn migrate_hash_file_names(state: &Arc<AppState>) {
    let dir = save_dir(state);
    let Ok(items) = std::fs::read_dir(&dir) else {
        return;
    };
    {
        let conn = state.db.lock_ok();
        for item in items.flatten() {
            let old_path = item.path();
            if !old_path.is_file() {
                continue;
            }
            let old_name = item.file_name().to_string_lossy().to_string();
            let friendly = friendly_incoming_name(&old_name);
            if friendly == old_name {
                continue;
            }
            let target = unique_dest(&dir, &friendly);
            if std::fs::rename(&old_path, &target).is_err() {
                continue;
            }
            let old_str = old_path.to_string_lossy().to_string();
            let new_str = target.to_string_lossy().to_string();
            let _ = conn.execute(
                "UPDATE entries SET content = ?1 WHERE content = ?2",
                rusqlite::params![new_str, old_str],
            );
        }
    }
}

fn save_dir(state: &Arc<AppState>) -> PathBuf {
    let s = state.settings.lock_ok();
    let dir = s.lan_save_dir.trim().to_string();
    drop(s);
    if dir.is_empty() {
        state.data_dir.join("transfers")
    } else {
        PathBuf::from(dir)
    }
}

fn build_text_entry(
    content: &str,
    source: &str,
    device_id: &str,
    device_name: &str,
) -> ClipboardEntry {
    let now = now();
    let preview: String = content.chars().take(PREVIEW_LEN).collect();
    ClipboardEntry {
        id: 0,
        content_type: "text".to_string(),
        content: content.to_string(),
        html_content: None,
        source_app: source.to_string(),
        source_app_path: None,
        thumbnail: None,
        timestamp: now,
        created_at: now,
        last_used_at: now,
        sort_at: now,
        preview,
        is_pinned: false,
        is_favorite: false,
        is_external: false,
        pinned_order: 0,
        file_preview_exists: false,
        app_icon: None,
        file_icon: None,
        tags: Vec::new(),
        note: String::new(),
        use_count: 0,
        device_id: device_id.to_string(),
        device_name: device_name.to_string(),
        file_refs: Vec::new(),
        ocr_text: String::new(),
    }
}

fn build_file_entry(
    file_path: &str,
    source: &str,
    device_id: &str,
    device_name: &str,
) -> ClipboardEntry {
    let now = now();
    let name = std::path::Path::new(file_path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(file_path)
        .to_string();
    ClipboardEntry {
        id: 0,
        content_type: "file".to_string(),
        content: file_path.to_string(),
        html_content: None,
        source_app: source.to_string(),
        source_app_path: None,
        thumbnail: None,
        timestamp: now,
        created_at: now,
        last_used_at: now,
        sort_at: now,
        preview: name,
        is_pinned: false,
        is_favorite: false,
        is_external: true,
        pinned_order: 0,
        file_preview_exists: false,
        app_icon: None,
        file_icon: None,
        tags: Vec::new(),
        note: String::new(),
        use_count: 0,
        device_id: device_id.to_string(),
        device_name: device_name.to_string(),
        file_refs: Vec::new(),
        ocr_text: String::new(),
    }
}

/// 文本并入本地：去重后入库，写历史并按需通知。
fn ingest_text(ctx: &LanCtx, payload: TextPayload) -> LanMessage {
    let sender_name = if payload.sender_name.trim().is_empty() {
        "局域网设备".to_string()
    } else {
        payload.sender_name.trim().to_string()
    };
    let sender_id = if payload.sender_id.trim().is_empty() {
        uuid::Uuid::new_v4().simple().to_string()
    } else {
        payload.sender_id.trim().to_string()
    };
    let content = payload.content.trim().to_string();
    let msg = LanMessage {
        id: next_id(),
        direction: "in".to_string(),
        msg_type: "text".to_string(),
        content: content.clone(),
        timestamp: now(),
        sender_id: sender_id.clone(),
        sender_name: sender_name.clone(),
        file_path: None,
    };

    let mut inserted = false;
    if !content.is_empty() {
        let conn = ctx.state.db.lock_ok();
        // 加密开启时库内为密文，跳过失效的库内查重，避免重复入库。
        let dup = !crypto::entries_encryption_enabled()
            && db::exists(&conn, "text", &content).unwrap_or(false);
        if !dup {
            let entry = build_text_entry(&content, &sender_name, &sender_id, &sender_name);
            inserted = db::insert_entry(&conn, &entry).is_ok();
        }
    }
    push_history(msg.clone());

    let (notify, auto_copy) = {
        let s = ctx.state.settings.lock_ok();
        (s.lan_notify, s.lan_auto_copy)
    };
    if inserted && auto_copy {
        // 本程序自己写剪贴板：抑制一轮采集，避免收到的文本又被当成新条目记一次。
        crate::collector::suppress_for(2500);
        if let Ok(mut cb) = Clipboard::new() {
            let _ = cb.set_text(content.clone());
        }
    }
    if inserted && notify {
        crate::notify::show(&ctx.state, &ctx.app, "局域网互传", &format!("收到来自 {} 的文本", sender_name));
    }
    msg
}

/// 文件条目去重入库（复用：单文件上传、分片合并、文件夹批量接收）。
fn ingest_file_entry(
    state: &Arc<AppState>,
    path_str: &str,
    sender_name: &str,
    sender_id: &str,
) -> bool {
    let conn = state.db.lock_ok();
    let dup = db::exists(&conn, "file", path_str).unwrap_or(false);
    if dup {
        return false;
    }
    let entry = build_file_entry(path_str, sender_name, sender_id, sender_name);
    db::insert_entry(&conn, &entry).is_ok()
}

/// 条目入库成功后，按开关用默认程序打开落盘文件（自动打开）。
fn maybe_auto_open(ctx: &LanCtx, path: &str, inserted: bool) {
    if !inserted {
        return;
    }
    let auto_open = ctx.state.settings.lock_ok().lan_auto_open;
    if !auto_open {
        return;
    }
    let _ = ctx.app.opener().open_path(path.to_string(), None::<&str>);
}

/// 接收 multipart 文件，落盘到保存目录后并入本地。
async fn ingest_upload(
    ctx: &LanCtx,
    multipart: &mut Multipart,
) -> Result<LanMessage, String> {
    let dir = save_dir(&ctx.state);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;

    let mut sender_name = "局域网设备".to_string();
    let mut sender_id = String::new();
    let mut file_path: Option<PathBuf> = None;
    // 加密标记可能排在文件字段之后，所以先攒着字节，循环结束再决定是否解密。
    let mut enc = false;
    let mut pending: Option<(String, Vec<u8>)> = None;

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| e.to_string())?
    {
        let name = field.name().unwrap_or("").to_string();
        if name == "sender_name" {
            let value = field.text().await.map_err(|e| e.to_string())?;
            if !value.trim().is_empty() {
                sender_name = value.trim().to_string();
            }
            continue;
        }
        if name == "sender_id" {
            let value = field.text().await.map_err(|e| e.to_string())?;
            sender_id = value.trim().to_string();
            continue;
        }
        if name == "enc" {
            enc = field.text().await.unwrap_or_default().trim() == "1";
            continue;
        }
        let file_name = field
            .file_name()
            .map(|n| n.to_string())
            .unwrap_or_else(|| format!("file-{}", now()));
        let bytes = field.bytes().await.map_err(|e| e.to_string())?;
        pending = Some((file_name, bytes.to_vec()));
    }

    if let Some((file_name, mut bytes)) = pending {
        if enc {
            bytes = lan_seal::open(&seal_keys(&ctx.state), &bytes).map_err(|e| e)?;
        }
        let safe = sanitize_name(&friendly_incoming_name(&file_name));
        let dest = unique_dest(&dir, &safe);
        std::fs::write(&dest, &bytes).map_err(|e| e.to_string())?;
        file_path = Some(dest);
    }

    let Some(path) = file_path else {
        return Err("未收到文件字段".to_string());
    };
    let path_str = path.to_string_lossy().to_string();

    let inserted = ingest_file_entry(&ctx.state, &path_str, &sender_name, &sender_id);
    maybe_auto_open(&ctx, &path_str, inserted);

    let msg = LanMessage {
        id: next_id(),
        direction: "in".to_string(),
        msg_type: "file".to_string(),
        content: path_str.clone(),
        timestamp: now(),
        sender_id: sender_id.clone(),
        sender_name: sender_name.clone(),
        file_path: Some(path_str),
    };
    push_history(msg.clone());

    let notify = ctx.state.settings.lock_ok().lan_notify;
    if inserted && notify {
        crate::notify::show(&ctx.state, &ctx.app, "局域网互传", &format!("收到来自 {} 的文件", sender_name));
    }
    Ok(msg)
}

/// 检查某文件名的分片是否全部到齐（0..chunk_total 的 part 均存在）。
fn chunks_complete(cdir: &PathBuf, chunk_total: i32) -> bool {
    (0..chunk_total).all(|i| cdir.join(format!("{i}.part")).exists())
}

/// 分片上传（大文件）：分片落临时目录，末片到齐后按序合并去重入库。
async fn upload_chunk_handler(
    AxumState(ctx): AxumState<LanCtx>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
    mut multipart: Multipart,
) -> Result<Json<LanMessage>, (StatusCode, String)> {
    check_auth(&ctx.state, &headers, &query)?;
    touch_active();
    let mut file_name = String::new();
    let mut chunk_index: i32 = 0;
    let mut chunk_total: i32 = 1;
    let mut sender_name = "局域网设备".to_string();
    let mut sender_id = String::new();
    let mut bytes: Option<Vec<u8>> = None;
    let mut enc = false;

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?
    {
        let name = field.name().unwrap_or("").to_string();
        match name.as_str() {
            "file_name" => {
                file_name = field.text().await.unwrap_or_default().trim().to_string()
            }
            "chunk_index" => {
                chunk_index = field
                    .text()
                    .await
                    .ok()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0)
            }
            "chunk_total" => {
                chunk_total = field
                    .text()
                    .await
                    .ok()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(1)
            }
            "sender_name" => {
                let v = field.text().await.unwrap_or_default();
                if !v.trim().is_empty() {
                    sender_name = v.trim().to_string();
                }
            }
            "sender_id" => {
                sender_id = field.text().await.unwrap_or_default().trim().to_string()
            }
            "enc" => {
                enc = field.text().await.unwrap_or_default().trim() == "1";
            }
            "file" => {
                bytes = Some(
                    field
                        .bytes()
                        .await
                        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?
                        .to_vec(),
                )
            }
            _ => {}
        }
    }

    if file_name.is_empty() || bytes.is_none() {
        return Err((StatusCode::BAD_REQUEST, "缺少分片数据".to_string()));
    }
    let mut bytes = bytes.unwrap();
    if enc {
        bytes = lan_seal::open(&seal_keys(&ctx.state), &bytes)
            .map_err(|e| (StatusCode::BAD_REQUEST, e))?;
    }
    let file_name = sanitize_name(&file_name);
    let cdir = chunk_dir(&ctx.state, &file_name);
    std::fs::create_dir_all(&cdir).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    // 写分片（重试时覆盖同序号 part）。异步写，避免大分片阻塞 runtime。
    let part_path = cdir.join(format!("{chunk_index}.part"));
    tokio::fs::write(&part_path, &bytes)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let merged: Option<(String, bool)> = if chunks_complete(&cdir, chunk_total) {
        let dir = save_dir(&ctx.state);
        // 分片目录仍按原始名做键（保证多片一致），只在最终落盘时换成可读名
        let friendly = sanitize_name(&friendly_incoming_name(&file_name));
        let dest = unique_dest(&dir, &friendly);
        let merge_dir = cdir.clone();
        let merge_dest = dest.clone();
        let merge_total = chunk_total;
        tokio::task::spawn_blocking(move || -> std::io::Result<()> {
            std::fs::create_dir_all(&dir)?;
            let mut out = std::fs::File::create(&merge_dest)?;
            for i in 0..merge_total {
                let part = merge_dir.join(format!("{i}.part"));
                let mut input = std::fs::File::open(&part)?;
                std::io::copy(&mut input, &mut out)?;
                let _ = std::fs::remove_file(&part);
            }
            std::io::Write::flush(&mut out)?;
            Ok(())
        })
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        let _ = std::fs::remove_dir(&cdir);
        chunks().lock_ok().remove(&file_name);

        let path_str = dest.to_string_lossy().to_string();
        let inserted = ingest_file_entry(&ctx.state, &path_str, &sender_name, &sender_id);
        maybe_auto_open(&ctx, &path_str, inserted);
        Some((path_str, inserted))
    } else {
        chunks().lock_ok().insert(file_name.clone());
        None
    };

    let msg = LanMessage {
        id: next_id(),
        direction: "in".to_string(),
        msg_type: if merged.is_some() { "file" } else { "chunk" }.to_string(),
        content: merged
            .as_ref()
            .map(|(p, _)| p.clone())
            .unwrap_or_else(|| format!("分片 {chunk_index}/{chunk_total}")),
        timestamp: now(),
        sender_id: sender_id.clone(),
        sender_name: sender_name.clone(),
        file_path: merged.as_ref().map(|(p, _)| p.clone()),
    };
    // 只在文件集齐时记入历史；中间分片不落历史，否则互传列表会被「分片 3/7」刷满
    if merged.is_some() {
        push_history(msg.clone());
    }

    let notify = ctx.state.settings.lock_ok().lan_notify;
    if let Some((_, true)) = merged {
        if notify {
            crate::notify::show(
                &ctx.state,
                &ctx.app,
                "局域网互传",
                &format!("收到来自 {} 的文件", sender_name),
            );
        }
    }
    Ok(Json(msg))
}

/// 文件夹接收：multipart 多文件，字段名即相对路径，保持目录结构落盘后批量入库。
async fn upload_folder_handler(
    AxumState(ctx): AxumState<LanCtx>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
    mut multipart: Multipart,
) -> Result<Json<LanMessage>, (StatusCode, String)> {
    check_auth(&ctx.state, &headers, &query)?;
    touch_active();
    let dir = save_dir(&ctx.state);
    std::fs::create_dir_all(&dir).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let mut sender_name = "局域网设备".to_string();
    let mut sender_id = String::new();
    let mut count = 0usize;
    let mut first_path: Option<String> = None;
    // 客户端若声明加密，文件体按 PP1 信封解开再落盘；enc 需排在文件字段之前。
    let mut enc = false;

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?
    {
        let rel = field.name().unwrap_or("").to_string();
        if rel == "sender_name" {
            let v = field.text().await.unwrap_or_default();
            if !v.trim().is_empty() {
                sender_name = v.trim().to_string();
            }
            continue;
        }
        if rel == "sender_id" {
            sender_id = field.text().await.unwrap_or_default().trim().to_string();
            continue;
        }
        if rel == "enc" {
            enc = field.text().await.unwrap_or_default().trim() == "1";
            continue;
        }
        let raw_bytes = field.bytes().await.map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
        let bytes = if enc {
            lan_seal::open(&seal_keys(&ctx.state), &raw_bytes)
                .map_err(|e| (StatusCode::BAD_REQUEST, e))?
        } else {
            raw_bytes.to_vec()
        };
        // 清洗相对路径，剔除路径穿越段，逐段消毒后重组
        let rel_parts: Vec<String> = rel
            .split('/')
            .filter(|p| !p.is_empty() && *p != "." && *p != "..")
            .map(sanitize_name)
            .filter(|p| !p.is_empty())
            .collect();
        if rel_parts.is_empty() {
            continue;
        }
        let dest = dir.join(rel_parts.iter().collect::<PathBuf>());
        if let Some(parent) = dest.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(&dest, &bytes).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        let path_str = dest.to_string_lossy().to_string();
        let inserted = ingest_file_entry(&ctx.state, &path_str, &sender_name, &sender_id);
        maybe_auto_open(&ctx, &path_str, inserted);
        if inserted {
            count += 1;
            first_path = first_path.or(Some(path_str));
        }
    }

    let msg = LanMessage {
        id: next_id(),
        direction: "in".to_string(),
        msg_type: "folder".to_string(),
        content: format!("{count} 个文件"),
        timestamp: now(),
        sender_id,
        sender_name,
        file_path: first_path,
    };
    push_history(msg.clone());
    Ok(Json(msg))
}

/// 手机端「复制图片 → 粘贴到网页」时，浏览器往往把 blob 命名成一串哈希
/// （如 `ffeb3abe…ed899.webp`），落盘后在列表里就是一坨看不懂的字符。
/// 这里把这类无信息量的名字换成可读名（`手机图片.webp`），重名交给 `unique_dest` 追加 ` (2)`。
fn friendly_incoming_name(name: &str) -> String {
    let path = std::path::Path::new(name);
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let ext = path
        .extension()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();

    let generic = matches!(
        stem.to_lowercase().as_str(),
        "" | "image" | "blob" | "file" | "upload" | "unnamed" | "untitled" | "未命名"
    );
    let hex_like = stem.len() >= 16 && stem.chars().all(|c| c.is_ascii_hexdigit());
    let digits_like = stem.len() >= 13 && stem.chars().all(|c| c.is_ascii_digit());
    // 32/64 位哈希可能含非十六进制字符（base64url），长且无分隔符也按无意义处理
    let hash_like = stem.len() >= 24
        && stem
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');

    if !(generic || hex_like || digits_like || hash_like) {
        return name.to_string();
    }

    let prefix = match ext.as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "heic" | "heif" | "avif" => "手机图片",
        "mp4" | "mov" | "mkv" | "avi" | "webm" | "m4v" => "手机视频",
        "mp3" | "m4a" | "aac" | "wav" | "amr" | "ogg" | "opus" => "手机录音",
        _ => "手机文件",
    };
    if ext.is_empty() {
        prefix.to_string()
    } else {
        format!("{prefix}.{ext}")
    }
}

fn sanitize_name(name: &str) -> String {
    // 只替换 Windows 不允许的字符与控制符，空格、括号、中文标点等一律原样保留，
    // 否则「手机截图 2026-12-21.png」会变成「手机截图_2026-12-21.png」。
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if (c as u32) < 0x20 => '_',
            c => c,
        })
        .collect();
    let trimmed = cleaned.trim().trim_end_matches('.').trim();
    if trimmed.is_empty() {
        "file".to_string()
    } else {
        trimmed.to_string()
    }
}

/// 落盘文件名尽量保留对端原始文件名：重名时追加 “ (2)”“ (3)”，
/// 不再加时间戳前缀——否则列表里看到的是 `1797854093418-photo.png` 这种串。
fn unique_dest(dir: &std::path::Path, name: &str) -> PathBuf {
    let safe = if name.trim().is_empty() {
        "file".to_string()
    } else {
        sanitize_name(name)
    };
    let first = dir.join(&safe);
    if !first.exists() {
        return first;
    }
    let path = std::path::Path::new(&safe);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(&safe)
        .to_string();
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
    for n in 2..1000 {
        let candidate = if ext.is_empty() {
            dir.join(format!("{stem} ({n})"))
        } else {
            dir.join(format!("{stem} ({n}).{ext}"))
        };
        if !candidate.exists() {
            return candidate;
        }
    }
    dir.join(format!("{}-{}", now(), safe))
}

/// 内容指纹（SHA-256 前 16 hex），回补副本按指纹分目录去重。
/// 逐块喂给 hasher，再取前 16 字节十六进制：大文件不用整份进内存。
fn file_fingerprint_streaming(path: &std::path::Path) -> std::io::Result<String> {
    use std::io::Read;
    let mut hasher = Sha256::new();
    let mut file = std::fs::File::open(path)?;
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(fingerprint_of(hasher))
}

fn fingerprint_of(hasher: Sha256) -> String {
    let digest = hasher.finalize();
    let mut out = String::with_capacity(32);
    for b in digest.iter().take(16) {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

// ---- HTTP handlers ----

/// 把磁盘文件包成流式响应：大文件不再整份读进内存，也不会卡住 async 运行时。
/// 回传文件字节。`keys` 有值时按 256 KB 明文块封成 `[4B BE 长度][PP1 信封]` 的流，
/// 边读边加密，峰值内存只有一块；否则按原始字节直传（旧对端兼容）。
async fn stream_file_response(
    path: &str,
    keys: Option<lan_seal::LanKeys>,
) -> Result<Response, (StatusCode, String)> {
    let file = tokio::fs::File::open(path)
        .await
        .map_err(|e| (StatusCode::NOT_FOUND, format!("文件不可读：{e}")))?;
    let len = file
        .metadata()
        .await
        .map(|m| m.len())
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    if let Some(keys) = keys {
        const BLOCK: usize = 256 * 1024;
        let state = (tokio::io::BufReader::new(file), keys, vec![0u8; BLOCK]);
        let stream = futures_util::stream::unfold(
            state,
            |(mut reader, keys, mut buf)| async move {
                let mut filled = 0usize;
                while filled < buf.len() {
                    match reader.read(&mut buf[filled..]).await {
                        Ok(0) => break,
                        Ok(n) => filled += n,
                        Err(_) => break,
                    }
                }
                if filled == 0 {
                    return None;
                }
                let sealed = lan_seal::seal(&keys, &buf[..filled]);
                let mut out = Vec::with_capacity(4 + sealed.len());
                out.extend_from_slice(&(sealed.len() as u32).to_be_bytes());
                out.extend_from_slice(&sealed);
                let chunk = axum::body::Bytes::from(out);
                Some((Ok::<_, std::io::Error>(chunk), (reader, keys, buf)))
            },
        );
        let mut resp = Body::from_stream(stream).into_response();
        let headers = resp.headers_mut();
        headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/octet-stream"));
        headers.insert("X-Lan-Enc", HeaderValue::from_static("1"));
        return Ok(resp);
    }
    let body = Body::from_stream(ReaderStream::new(tokio::io::BufReader::new(file)));
    let mut resp = body.into_response();
    let headers = resp.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/octet-stream"));
    if let Ok(v) = HeaderValue::from_str(&len.to_string()) {
        headers.insert(header::CONTENT_LENGTH, v);
    }
    Ok(resp)
}

/// 回取本机条目对应的磁盘文件，供其他设备经下载 URL 拉取。
async fn download_handler(
    AxumState(ctx): AxumState<LanCtx>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
    Path(id): Path<i64>,
) -> Result<Response, (StatusCode, String)> {
    check_auth(&ctx.state, &headers, &query)?;
    let entry = {
        let conn = ctx.state.db.lock_ok();
        db::get_entry(&conn, id)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
            .ok_or((StatusCode::NOT_FOUND, "条目不存在".to_string()))?
    };
    let first = entry
        .content
        .lines()
        .find(|p| !p.trim().is_empty())
        .unwrap_or("");
    stream_file_response(first.trim(), if wants_enc(&headers) { Some(seal_keys(&ctx.state)) } else { None }).await
}

/// 入站文件落盘时会加时间戳前缀（`1797848274873-x.png`），对端拉取时只知道原始文件名，
/// 所以按「完全相同」或「以 -原名 结尾」两种形式匹配，否则 pull 永远 404。
fn file_name_matches(stored: &str, wanted: &str) -> bool {
    if stored == wanted || stored.ends_with(&format!("-{wanted}")) {
        return true;
    }
    // 新增的重名副本形如 “photo (2).png”：对端只知道 “photo.png”，这里也要认得。
    let stored_path = std::path::Path::new(stored);
    let stem = stored_path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let ext = stored_path.extension().and_then(|s| s.to_str()).unwrap_or("");
    let suffix = stem.rsplit_once(" (").map(|(_, n)| n.trim_end_matches(')'));
    if let Some(n) = suffix {
        if n.chars().all(|c| c.is_ascii_digit()) {
            let original = if ext.is_empty() {
                stem.rsplit_once(" (").map(|(base, _)| base.to_string()).unwrap_or_default()
            } else {
                stem.rsplit_once(" (").map(|(base, _)| format!("{base}.{ext}")).unwrap_or_default()
            };
            return original == wanted;
        }
    }
    false
}

/// 按文件名在本机条目里寻址并回传文件字节，供对端拉取缺失的 file/video 本体。
async fn pull_handler(
    AxumState(ctx): AxumState<LanCtx>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> Result<Response, (StatusCode, String)> {
    // 与其它入站接口一致：请求头优先，其次 token 查询参数（对端用 URL 携带令牌时也能拉取）。
    check_auth(&ctx.state, &headers, &query)?;
    touch_active();
    let name = headers
        .get("X-File-Name")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .trim()
        .to_string();
    if name.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "缺少文件名".to_string()));
    }
    let target = {
        let conn = ctx.state.db.lock_ok();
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
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .into_iter()
        .find(|e| {
            (e.content_type == "file" || e.content_type == "video")
                && e.content.lines().any(|p| {
                    p.trim() != ""
                        && PathBuf::from(p.trim())
                            .file_name()
                            .and_then(|n| n.to_str())
                            .map(|n| file_name_matches(n, &name))
                            .unwrap_or(false)
                })
        })
    };
    let Some(entry) = target else {
        return Err((StatusCode::NOT_FOUND, "对端无此文件".to_string()));
    };
    let first = entry
        .content
        .lines()
        .find(|p| !p.trim().is_empty() && PathBuf::from(p.trim()).exists())
        .unwrap_or("");
    stream_file_response(first.trim(), if wants_enc(&headers) { Some(seal_keys(&ctx.state)) } else { None }).await
}

/// 根路径：给手机浏览器看的互传页面。页面本身不含任何内容数据，
/// 配对与收发都要令牌，所以公开静态页不会泄露剪贴板内容。
/// 页面不缓存：加密协议随版本走，手机留着旧页面会出现「解不开」的假故障。
async fn index_handler() -> Response {
    let mut resp = Html(WEB_INDEX).into_response();
    resp.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-store, must-revalidate"),
    );
    resp
}

/// 网页版读取「最近互传」：只回传局域网通道历史，不是整份剪贴板，
/// 且必须带令牌，避免同一网段的人直接翻看。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebState {
    device_id: String,
    device_name: String,
    messages: Vec<LanMessage>,
}

async fn web_state_handler(
    AxumState(ctx): AxumState<LanCtx>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    check_auth(&ctx.state, &headers, &query)?;
    touch_active();
    // 网页每次轮询都算一次「在线」心跳
    mark_web_session(query.get("cid").map(|s| s.as_str()).unwrap_or(""));
    let (device_id, device_name) = local_device(&ctx.state);
    let mut messages = history().lock_ok().clone();
    // 历史按时间正序存，网页只取最近 60 条
    if messages.len() > 60 {
        messages = messages.split_off(messages.len() - 60);
    }
    json_maybe_sealed(
        &ctx.state,
        wants_enc(&headers),
        &WebState {
            device_id,
            device_name,
            messages,
        },
    )
}

/// 网页读取电脑最近的文字条目（只读、需令牌），让互传变成双向：
/// 手机不仅能把内容推过来，也能把电脑上的内容复制回手机。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebClip {
    id: i64,
    content: String,
    source_app: String,
    timestamp: i64,
    is_pinned: bool,
    is_favorite: bool,
}

async fn clips_handler(
    AxumState(ctx): AxumState<LanCtx>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    check_auth(&ctx.state, &headers, &query)?;
    touch_active();
    mark_web_session(query.get("cid").map(|s| s.as_str()).unwrap_or(""));
    let limit: i64 = query
        .get("limit")
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(20)
        .clamp(1, 60);
    let rows = {
        let conn = ctx.state.db.lock_ok();
        db::list_entries(&conn, None, Some("text"), None, false, None, None, None, true, limit, 0)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    };
    let out: Vec<WebClip> = rows
        .into_iter()
        .map(|e| {
            let mut content = e.content;
            // 网页单条上限 4000 字，避免长文把手机页面卡住
            if content.chars().count() > 4000 {
                content = content.chars().take(4000).collect::<String>() + "…";
            }
            WebClip {
                id: e.id,
                content,
                source_app: e.source_app,
                timestamp: e.timestamp,
                is_pinned: e.is_pinned,
                is_favorite: e.is_favorite,
            }
        })
        .collect();
    json_maybe_sealed(&ctx.state, wants_enc(&headers), &out)
}

async fn status_handler(AxumState(ctx): AxumState<LanCtx>) -> Json<LanStatus> {
    let save_dir = save_dir(&ctx.state);
    // 在线数 = WebSocket 设备 + 最近一分钟访问过网页的手机
    let online = online_map().lock_ok().len() + web_session_count();
    // 令牌绝不经 HTTP 下发：能读到 /status 的人本来就在同一网段，
    // 若把令牌带出去，等于把「读剪贴板 / 写内容」的钥匙公开在局域网里。
    // 界面需要的令牌走 Tauri 命令 lan_status（仅本进程可调）。
    Json(LanStatus {
        enabled: ACTIVE.load(Ordering::Relaxed),
        port: PORT.load(Ordering::Relaxed),
        ip: local_ip(),
        online,
        save_dir: save_dir.to_string_lossy().to_string(),
        token: String::new(),
    })
}

/// 自助配对：只有在「允许配对」窗口内才把本机令牌交给请求方。
/// 窗口由用户在本机点开（最长 10 分钟），过期即失效，令牌不再有其它外部出口。
async fn pair_handler(
    AxumState(ctx): AxumState<LanCtx>,
) -> Result<Json<PairReply>, (StatusCode, String)> {
    let until = ctx.state.settings.lock_ok().lan_pair_until;
    if until <= 0 || now() > until {
        return Err((StatusCode::FORBIDDEN, "对方未允许配对".to_string()));
    }
    touch_active();
    let (device_id, device_name) = local_device(&ctx.state);
    Ok(Json(PairReply {
        token: local_token(&ctx.state),
        device_id,
        device_name,
    }))
}

async fn send_text_handler(
    AxumState(ctx): AxumState<LanCtx>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
    Json(body): Json<serde_json::Value>,
) -> Result<Json<LanMessage>, (StatusCode, String)> {
    check_auth(&ctx.state, &headers, &query)?;
    touch_active();
    let raw = serde_json::to_vec(&body).unwrap_or_default();
    let plain = unwrap_envelope(&ctx.state, &raw)?;
    let payload: TextPayload = serde_json::from_slice(&plain)
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("载荷格式错误：{e}")))?;
    Ok(Json(ingest_text(&ctx, payload)))
}

async fn upload_handler(
    AxumState(ctx): AxumState<LanCtx>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
    mut multipart: Multipart,
) -> Result<Json<LanMessage>, (StatusCode, String)> {
    check_auth(&ctx.state, &headers, &query)?;
    touch_active();
    match ingest_upload(&ctx, &mut multipart).await {
        Ok(msg) => Ok(Json(msg)),
        Err(e) => Err((StatusCode::BAD_REQUEST, e)),
    }
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    AxumState(ctx): AxumState<LanCtx>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> axum::response::Response {
    if check_auth(&ctx.state, &headers, &query).is_err() {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let device_id = uuid::Uuid::new_v4().simple().to_string();
    ws.on_upgrade(move |socket| handle_socket(socket, ctx, device_id))
}

async fn handle_socket(
    mut socket: axum::extract::ws::WebSocket,
    ctx: LanCtx,
    device_id: String,
) {
    let label = if device_id.len() >= 6 { &device_id[..6] } else { &device_id[..] };
    let name = format!("设备 {label}");
    {
        let mut online = online_map().lock_ok();
        online.insert(
            device_id.clone(),
            DeviceInfo {
                id: device_id.clone(),
                name,
                last_seen: now(),
            },
        );
    }
    touch_active();

    while let Some(Ok(msg)) = socket.recv().await {
        if let axum::extract::ws::Message::Text(text) = msg {
            if let Ok(p) = serde_json::from_str::<TextPayload>(&text) {
                let _ = ingest_text(&ctx, p);
            }
            touch_active();
            if let Some(mut online) = online_map().lock().ok() {
                if let Some(d) = online.get_mut(&device_id) {
                    d.last_seen = now();
                }
            }
        }
    }
    online_map().lock_ok().remove(&device_id);
}

// ---- 服务启停 ----

/// 路由表（不含状态）。单独成函数，便于单测直接构建以校验路径合法性：
/// axum 0.8 对 `:id` 这类旧写法会在建表时 panic，而本项目 release 档 panic=abort，会直接崩进程。
fn routes() -> Router<LanCtx> {
    Router::new()
        .route("/", get(index_handler))
        .route("/index.html", get(index_handler))
        .route("/favicon.ico", get(|| async { StatusCode::NO_CONTENT }))
        .route("/messages", get(web_state_handler))
        .route("/clips", get(clips_handler))
        .route("/status", get(status_handler))
        .route("/send_text", post(send_text_handler))
        .route("/upload", post(upload_handler))
        .route("/upload_chunk", post(upload_chunk_handler))
        .route("/upload_folder", post(upload_folder_handler))
        .route("/download/{id}", get(download_handler))
        .route("/pull", get(pull_handler))
        .route("/pair", get(pair_handler))
        .route("/ws", get(ws_handler))
        // 放宽请求体上限：axum 默认 2 MB，手机照片/大文件会直接被拒（400）
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
}

fn build_router(state: Arc<AppState>, app: AppHandle) -> Router {
    routes().with_state(LanCtx { state, app })
}

// ---- 设备发现（UDP 广播，不含令牌）----

/// 广播自己 + 收取同网段广播；只暴露名称/地址/版本，令牌必须经 `/pair` 在配对窗口内换。
async fn discovery_loop(state: Arc<AppState>) {
    let sock = match tokio::net::UdpSocket::bind(("0.0.0.0", DISCOVERY_PORT)).await {
        Ok(s) => s,
        // 端口被占（例如同机第二次启动）时静默退出：发现失败不影响互传本身。
        Err(_) => return,
    };
    let _ = sock.set_broadcast(true);
    let mut ticker = tokio::time::interval(Duration::from_secs(BEACON_EVERY_SECS));
    let mut buf = [0u8; 2048];
    loop {
        tokio::select! {
            _ = ticker.tick() => {
                let (own_id, own_name) = local_device(&state);
                if !own_id.is_empty() {
                    let beacon = Beacon {
                        app: "phraseperch",
                        id: own_id.clone(),
                        name: own_name,
                        port: PORT.load(Ordering::Relaxed),
                        ip: local_ip(),
                        ver: env!("CARGO_PKG_VERSION"),
                    };
                    if let Ok(bytes) = serde_json::to_vec(&beacon) {
                        let _ = sock
                            .send_to(&bytes, ("255.255.255.255", DISCOVERY_PORT))
                            .await;
                    }
                }
                let now_ms = now();
                peers()
                    .lock_ok()
                    .retain(|_, p| now_ms - p.last_seen <= PEER_TTL_MS);
            }
            recv = sock.recv_from(&mut buf) => {
                let Ok((len, from)) = recv else { continue };
                let Ok(v) = serde_json::from_slice::<serde_json::Value>(&buf[..len]) else {
                    continue;
                };
                if v.get("app").and_then(|x| x.as_str()) != Some("phraseperch") {
                    continue;
                }
                let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
                let (own_id, _) = local_device(&state);
                if id.is_empty() || id == own_id {
                    continue;
                }
                let port = v.get("port").and_then(|x| x.as_i64()).unwrap_or(0) as i32;
                if !(1..=65535).contains(&port) {
                    continue;
                }
                // 以广播包的源地址为准（多网卡/虚拟网卡时比对方自报的 ip 更可靠）。
                let ip = from.ip().to_string();
                let name = v
                    .get("name")
                    .and_then(|x| x.as_str())
                    .unwrap_or("陌生设备")
                    .to_string();
                let version = v
                    .get("ver")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string();
                peers().lock_ok().insert(
                    id.clone(),
                    LanPeer {
                        id,
                        name,
                        ip: ip.clone(),
                        port,
                        version,
                        host: format!("{ip}:{port}"),
                        address: format!("http://{ip}:{port}"),
                        last_seen: now(),
                    },
                );
            }
        }
    }
}

/// 本机发现到的同网段设备，按名称排序。
#[tauri::command]
pub fn lan_peers() -> Vec<LanPeer> {
    let mut list: Vec<LanPeer> = peers().lock_ok().values().cloned().collect();
    list.sort_by(|a, b| a.name.cmp(&b.name));
    list
}

/// 打开自助配对窗口：窗口内对端请求 `/pair` 才会拿到本机令牌。
#[tauri::command]
pub fn lan_pair_open(state: tauri::State<'_, Arc<AppState>>, seconds: Option<i64>) -> Result<i64, String> {
    let secs = seconds.unwrap_or(PAIR_WINDOW_MS / 1000).clamp(30, 600);
    let until = now() + secs * 1000;
    {
        let mut s = state.settings.lock_ok();
        s.lan_pair_until = until;
        crate::settings::save(&state.data_dir, &s)?;
    }
    Ok(until)
}

/// 一键配对：把某个发现到的设备设为推送目标，并向它换取令牌。
#[tauri::command]
pub async fn lan_pair_apply(
    state: tauri::State<'_, Arc<AppState>>,
    target: String,
) -> Result<LanPeer, String> {
    let addr = normalize_target(&target);
    if addr.is_empty() {
        return Err("目标设备地址为空".to_string());
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .get(format!("{addr}/pair"))
        .send()
        .await
        .map_err(|e| format!("连接对方失败：{e}"))?;
    if resp.status() == reqwest::StatusCode::FORBIDDEN {
        return Err("对方还没允许配对：请在那台设备的设置里点『允许配对』".to_string());
    }
    if !resp.status().is_success() {
        return Err(format!("对方返回 {}", resp.status()));
    }
    let reply: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    let token = reply
        .get("token")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    if token.is_empty() {
        return Err("对方没有返回令牌".to_string());
    }
    let peer = LanPeer {
        id: reply
            .get("deviceId")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        name: reply
            .get("deviceName")
            .and_then(|v| v.as_str())
            .unwrap_or("目标设备")
            .to_string(),
        ip: addr
            .trim_start_matches("http://")
            .trim_start_matches("https://")
            .split(':')
            .next()
            .unwrap_or("")
            .to_string(),
        port: 0,
        version: String::new(),
        host: addr
            .trim_start_matches("http://")
            .trim_start_matches("https://")
            .to_string(),
        address: addr.clone(),
        last_seen: now(),
    };
    {
        let mut s = state.settings.lock_ok();
        s.lan_target = peer.host.clone();
        s.lan_target_token = token;
        crate::settings::save(&state.data_dir, &s)?;
    }
    Ok(peer)
}

/// 启动局域网服务；返回实际监听端口。
pub async fn lan_start(app: AppHandle, state: Arc<AppState>) -> Result<i32, String> {
    if ACTIVE.load(Ordering::Relaxed) {
        return Ok(PORT.load(Ordering::Relaxed));
    }
    let port = state.settings.lock_ok().lan_port.clamp(1, 65535);
    let listener = TcpListener::bind(("0.0.0.0", port as u16))
        .await
        .map_err(|e| format!("绑定端口 {port} 失败：{e}"))?;
    let actual = listener
        .local_addr()
        .map(|a| a.port() as i32)
        .unwrap_or(port);

    let (tx, _rx) = watch::channel(false);
    let router = build_router(state.clone(), app);
    let handle = tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });

    touch_active();
    // 设备发现与 HTTP 服务同生命周期：服务关了就不再广播。
    {
        let mut guard = DISCOVERY.lock_ok();
        if let Some(old) = guard.take() {
            old.abort();
        }
        *guard = Some(tokio::spawn(discovery_loop(state.clone())));
    }
    let watchdog = tokio::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(30));
        loop {
            interval.tick().await;
            let auto_close = {
                let s = state.settings.lock_ok();
                s.lan_auto_close
            };
            if !auto_close || !online_map().lock_ok().is_empty() || web_session_count() > 0 {
                continue;
            }
            let idle = now() as i64 - LAST_ACTIVE.load(Ordering::Relaxed) as i64;
            if idle >= IDLE_CLOSE_MS {
                lan_stop();
                break;
            }
        }
    });

    *SERVER.lock_ok() = Some(handle);
    *WATCHDOG.lock_ok() = Some(watchdog);
    *SHUTDOWN.lock_ok() = Some(tx);
    PORT.store(actual, Ordering::Relaxed);
    ACTIVE.store(true, Ordering::Relaxed);
    Ok(actual)
}

/// 停止局域网服务。
pub fn lan_stop() {
    if let Some(tx) = SHUTDOWN.lock_ok().take() {
        let _ = tx.send(true);
    }
    if let Some(handle) = SERVER.lock_ok().take() {
        handle.abort();
    }
    if let Some(watchdog) = WATCHDOG.lock_ok().take() {
        watchdog.abort();
    }
    if let Some(disc) = DISCOVERY.lock_ok().take() {
        disc.abort();
    }
    peers().lock_ok().clear();
    ACTIVE.store(false, Ordering::Relaxed);
    PORT.store(0, Ordering::Relaxed);
    LAST_ACTIVE.store(0, Ordering::Relaxed);
    online_map().lock_ok().clear();
}

#[tauri::command]
pub async fn lan_status(state: tauri::State<'_, Arc<AppState>>) -> Result<LanStatus, String> {
    let save_dir = save_dir(&state);
    Ok(LanStatus {
        enabled: ACTIVE.load(Ordering::Relaxed),
        port: PORT.load(Ordering::Relaxed),
        ip: local_ip(),
        online: online_map().lock_ok().len(),
        save_dir: save_dir.to_string_lossy().to_string(),
        token: local_token(&state),
    })
}

#[tauri::command]
pub async fn lan_start_command(
    app: AppHandle,
    state: tauri::State<'_, Arc<AppState>>,
) -> Result<i32, String> {
    lan_start(app, state.inner().clone()).await
}

#[tauri::command]
pub fn lan_stop_command() {
    lan_stop();
}

#[tauri::command]
pub fn lan_messages() -> Vec<LanMessage> {
    history().lock_ok().clone()
}

#[tauri::command]
pub fn lan_clear_history() -> usize {
    let mut h = history().lock_ok();
    let n = h.len();
    h.clear();
    n
}

#[tauri::command]
pub fn lan_open_folder(app: AppHandle, state: tauri::State<'_, Arc<AppState>>) -> Result<(), String> {
    let dir = save_dir(&state);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    app.opener()
        .open_path(dir.to_string_lossy().as_ref(), None::<&str>)
        .map_err(|e| format!("打开目录失败：{e}"))?;
    Ok(())
}

/// 规整目标地址：补全 http:// 前缀。
fn normalize_target(target: &str) -> String {
    let t = target.trim().to_string();
    if t.is_empty() {
        return t;
    }
    if t.starts_with("http://") || t.starts_with("https://") {
        t
    } else {
        format!("http://{t}")
    }
}

/// 本机配对令牌：首次使用生成随机 uuid 并回写配置持久化。
fn local_token(state: &Arc<AppState>) -> String {
    let mut s = state.settings.lock_ok();
    if s.lan_token.trim().is_empty() {
        let t = uuid::Uuid::new_v4().simple().to_string();
        s.lan_token = t.clone();
        let _ = crate::settings::save(&state.data_dir, &s);
        t
    } else {
        s.lan_token.clone()
    }
}

/// 校验入站写/下载请求：优先 `X-Lan-Token` 请求头，其次 `token` 查询参数。
fn check_auth(
    state: &Arc<AppState>,
    headers: &HeaderMap,
    query: &HashMap<String, String>,
) -> Result<(), (StatusCode, String)> {
    let token = local_token(state);
    if token.is_empty() {
        return Ok(());
    }
    let header = headers
        .get("X-Lan-Token")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let presented = if !header.is_empty() {
        header
    } else {
        query.get("token").map(|s| s.as_str()).unwrap_or("")
    };
    if presented == token {
        Ok(())
    } else {
        Err((StatusCode::UNAUTHORIZED, "未授权".to_string()))
    }
}

/// 读取本机设备标识与名称。
fn local_device(state: &Arc<AppState>) -> (String, String) {
    let s = state.settings.lock_ok();
    (s.device_id.clone(), s.device_name.clone())
}

// ===== 传输内容加密 =====
// 令牌只能证明「谁在说话」，证明不了「别人听不到」。这条链路上跑的是照片和验证码，
// 所以在 HTTP 之上再套一层 PP1 信封：手机网页与本机都按同一套派生规则加解密。

/// 入站请求是否要求加密回包：新版页面与新版客户端都会带 `X-Lan-Enc: 1`。
fn wants_enc(headers: &HeaderMap) -> bool {
    headers
        .get("X-Lan-Enc")
        .and_then(|v| v.to_str().ok())
        .map(|v| v.trim() == "1")
        .unwrap_or(false)
}

/// 服务端密钥：由本机配对令牌派生。
/// 令牌正常只生成一次，但仍按「令牌是否变化」判定缓存，
/// 避免有人手改 settings.json 换了令牌后缓存还停在旧值、整条链路解不开。
fn seal_keys(state: &Arc<AppState>) -> lan_seal::LanKeys {
    static CACHE: OnceLock<Mutex<(String, lan_seal::LanKeys)>> = OnceLock::new();
    let token = local_token(state);
    let cache = CACHE.get_or_init(|| Mutex::new((String::new(), lan_seal::derive(""))));
    let mut guard = cache.lock_ok();
    if guard.0 != token {
        *guard = (token.clone(), lan_seal::derive(&token));
    }
    guard.1.clone()
}

/// 解信封：`{"enc":"1","data":"base64"}` → 原始字节。非信封原样返回，
/// 这样手机留着旧页面（未带 enc）时仍能走明文，不至于整条链路失效。
fn unwrap_envelope(state: &Arc<AppState>, raw: &[u8]) -> Result<Vec<u8>, (StatusCode, String)> {
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(raw) else {
        return Ok(raw.to_vec());
    };
    if value.get("enc").and_then(|v| v.as_str()) != Some("1") {
        return Ok(raw.to_vec());
    }
    let b64 = value.get("data").and_then(|v| v.as_str()).unwrap_or("");
    let sealed = B64
        .decode(b64)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    lan_seal::open(&seal_keys(state), &sealed).map_err(|e| (StatusCode::BAD_REQUEST, e))
}

/// 读接口统一回包：要求加密时把整个 JSON 封成信封，否则按原文返回。
fn json_maybe_sealed<T: Serialize>(
    state: &Arc<AppState>,
    enc: bool,
    value: &T,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let raw = serde_json::to_vec(value)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    if !enc {
        return serde_json::from_slice(&raw)
            .map(Json)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()));
    }
    let sealed = lan_seal::seal(&seal_keys(state), &raw);
    Ok(Json(serde_json::json!({
        "enc": "1",
        "data": B64.encode(sealed),
    })))
}

/// 在线设备明细列表。
#[tauri::command]
pub fn lan_devices() -> Vec<DeviceInfo> {
    let ts = now();
    let mut out: Vec<DeviceInfo> = online_map().lock_ok().values().cloned().collect();
    let mut web = web_sessions().lock_ok();
    web.retain(|_, d| ts - d.last_seen <= WEB_TTL_MS);
    out.extend(web.values().cloned());
    out
}

/// 本机可用局域网地址（当前返回默认出口 IPv4；完整网卡枚举后置）。
#[tauri::command]
pub fn lan_local_addrs() -> Vec<String> {
    let ip = local_ip();
    if ip.is_empty() {
        Vec::new()
    } else {
        vec![ip]
    }
}

/// 应用内发送文本到目标设备；推送成功后写入本地历史。
#[tauri::command]
pub async fn lan_send_text(
    state: tauri::State<'_, Arc<AppState>>,
    content: String,
) -> Result<LanMessage, String> {
    let settings = state.settings.lock_ok().clone();
    let target = normalize_target(&settings.lan_target);
    // 没配目标地址就直接拒绝：以前会“假装成功”只写本地历史，用户以为发出去了。
    if target.is_empty() {
        return Err("未设置目标设备地址".to_string());
    }
    let (sender_id, sender_name) = local_device(&state);

    let msg = LanMessage {
        id: next_id(),
        direction: "out".to_string(),
        msg_type: "text".to_string(),
        content: content.clone(),
        timestamp: now(),
        sender_id: sender_id.clone(),
        sender_name: sender_name.clone(),
        file_path: None,
    };

    {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(15))
            .build()
            .map_err(|e| e.to_string())?;
        let payload = TextPayload {
            sender_id: sender_id.clone(),
            sender_name: sender_name.clone(),
            content: content.clone(),
        };
        // 出站一律封包：对端用同一把配对令牌派生密钥，明文只在两端内存里出现。
        let plain = serde_json::to_vec(&payload).map_err(|e| e.to_string())?;
        let sealed = lan_seal::seal(
            &lan_seal::derive(&settings.lan_target_token),
            &plain,
        );
        let envelope = serde_json::json!({ "enc": "1", "data": B64.encode(sealed) });
        let resp = client
            .post(format!("{target}/send_text"))
            .json(&envelope)
            .header("X-Lan-Token", &settings.lan_target_token)
            .header("X-Lan-Enc", "1")
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("远端返回 {}", resp.status()));
        }
    }
    push_history(msg.clone());
    Ok(msg)
}

/// 把指定条目对应的磁盘文件推送到目标设备（multipart 上传）。
#[tauri::command]
pub async fn lan_send_file(
    state: tauri::State<'_, Arc<AppState>>,
    entry_id: i64,
) -> Result<LanMessage, String> {
    let settings = state.settings.lock_ok().clone();
    let target = normalize_target(&settings.lan_target);
    if target.is_empty() {
        return Err("未设置目标设备地址".to_string());
    }

    let entry = {
        let conn = state.db.lock_ok();
        db::get_entry(&conn, entry_id)
            .map_err(|e| e.to_string())?
            .ok_or("条目不存在")?
    };
    let first = entry
        .content
        .lines()
        .find(|p| !p.trim().is_empty())
        .unwrap_or("")
        .trim()
        .to_string();
    if first.is_empty() {
        return Err("条目没有可用文件路径".to_string());
    }
    let file_name = std::path::Path::new(&first)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file")
        .to_string();

    // 分片加密上传：每片按 PP1 封包再发，服务端逐片解开后合并。
    // 这样既保住「内存只占一片」，也让电脑↔电脑传文件不再走明文。
    let mut file = tokio::fs::File::open(&first)
        .await
        .map_err(|e| format!("读取文件失败：{e}"))?;
    let len = file
        .metadata()
        .await
        .map(|m| m.len())
        .map_err(|e| format!("读取文件失败：{e}"))?;

    let (sender_id, sender_name) = local_device(&state);
    const CHUNK: usize = 1536 * 1024;
    let total = (((len + CHUNK as u64 - 1) / CHUNK as u64).max(1)) as i32;
    let keys = lan_seal::derive(&settings.lan_target_token);
    // 大文件按 30 分钟算，超时只看整体传输，不看单个读写停顿。
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30 * 60))
        .build()
        .map_err(|e| e.to_string())?;
    for index in 0..total {
        let mut buf = vec![0u8; CHUNK];
        let mut filled = 0usize;
        while filled < CHUNK {
            match file.read(&mut buf[filled..]).await {
                Ok(0) => break,
                Ok(n) => filled += n,
                Err(e) => return Err(format!("读取文件失败：{e}")),
            }
        }
        if filled == 0 && index > 0 {
            break;
        }
        let sealed = lan_seal::seal(&keys, &buf[..filled]);
        let form = reqwest::multipart::Form::new()
            .text("file_name", file_name.clone())
            .text("chunk_index", index.to_string())
            .text("chunk_total", total.to_string())
            .text("sender_id", sender_id.clone())
            .text("sender_name", sender_name.clone())
            .text("enc", "1")
            .part(
                "file",
                reqwest::multipart::Part::bytes(sealed).file_name(file_name.clone()),
            );
        let resp = client
            .post(format!("{target}/upload_chunk"))
            .multipart(form)
            .header("X-Lan-Token", &settings.lan_target_token)
            .header("X-Lan-Enc", "1")
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("远端返回 {}", resp.status()));
        }
    }

    let msg = LanMessage {
        id: next_id(),
        direction: "out".to_string(),
        msg_type: "file".to_string(),
        content: first.clone(),
        timestamp: now(),
        sender_id,
        sender_name,
        file_path: Some(first),
    };
    push_history(msg.clone());
    Ok(msg)
}

/// 从出站目标设备拉取缺失的 file/video 本体：按文件名寻址，下载落盘 files/ 并更新本地条目路径。
#[tauri::command]
pub async fn lan_pull_file(
    state: tauri::State<'_, Arc<AppState>>,
    entry_id: i64,
) -> Result<ClipboardEntry, String> {
    let settings = state.settings.lock_ok().clone();
    let target = normalize_target(&settings.lan_target);
    if target.is_empty() {
        return Err("未设置目标设备地址".to_string());
    }

    let entry = {
        let conn = state.db.lock_ok();
        db::get_entry(&conn, entry_id)
            .map_err(|e| e.to_string())?
            .ok_or("条目不存在")?
    };
    if entry.content_type != "file" && entry.content_type != "video" {
        return Err("仅文件/视频条目可拉取".to_string());
    }
    let missing = entry
        .content
        .lines()
        .find(|p| !p.trim().is_empty() && !PathBuf::from(p.trim()).exists())
        .ok_or("文件已在本机可用")?;
    let name = PathBuf::from(missing.trim())
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file")
        .to_string();

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30 * 60))
        .build()
        .map_err(|e| e.to_string())?;
    let mut resp = client
        .get(format!("{target}/pull"))
        .header("X-File-Name", &name)
        .header("X-Lan-Token", &settings.lan_target_token)
        .header("X-Lan-Enc", "1")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("对端返回 {}", resp.status()));
    }
    // 对端按块封包（`[4B BE 长度][PP1 信封]`）时这里逐块解；旧对端返回明文则原样落盘。
    let enc = resp
        .headers()
        .get("X-Lan-Enc")
        .and_then(|v| v.to_str().ok())
        .map(|v| v.trim() == "1")
        .unwrap_or(false);
    let keys = lan_seal::derive(&settings.lan_target_token);

    // 边收边落盘，再接流式哈希：几 GB 的条目也只占一个块缓冲。
    use tokio::io::AsyncWriteExt;
    let safe = sanitize_name(&name);
    let incoming = state.data_dir.join("files").join(".incoming");
    std::fs::create_dir_all(&incoming).map_err(|e| e.to_string())?;
    let tmp = incoming.join(format!("{}-{safe}.part", now()));
    {
        let mut out = tokio::fs::File::create(&tmp).await.map_err(|e| e.to_string())?;
        let mut pending: Vec<u8> = Vec::new();
        while let Some(chunk) = resp.chunk().await.map_err(|e| e.to_string())? {
            if !enc {
                out.write_all(&chunk).await.map_err(|e| e.to_string())?;
                continue;
            }
            pending.extend_from_slice(&chunk);
            loop {
                if pending.len() < 4 {
                    break;
                }
                let n = u32::from_be_bytes([pending[0], pending[1], pending[2], pending[3]]) as usize;
                if pending.len() < 4 + n {
                    break;
                }
                let plain = lan_seal::open(&keys, &pending[4..4 + n]).map_err(|e| e)?;
                out.write_all(&plain).await.map_err(|e| e.to_string())?;
                pending.drain(..4 + n);
            }
        }
        out.flush().await.map_err(|e| e.to_string())?;
    }
    let tmp_for_hash = tmp.clone();
    let hash = tokio::task::spawn_blocking(move || file_fingerprint_streaming(&tmp_for_hash))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;

    let dest = state.data_dir.join("files").join(&hash).join(&safe);
    let parent = dest.parent().map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    std::fs::create_dir_all(&parent).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &dest).map_err(|e| e.to_string())?;

    let new_content = entry
        .content
        .lines()
        .map(|p| {
            if p.trim() == missing.trim() {
                dest.to_string_lossy().into_owned()
            } else {
                p.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    {
        let conn = state.db.lock_ok();
        db::update_content(&conn, entry_id, &new_content, &entry.preview)
            .map_err(|e| e.to_string())?;
    }

    let mut updated = entry.clone();
    updated.content = new_content;
    updated.file_preview_exists = true;
    Ok(updated)
}


#[cfg(test)]
mod tests {
    use super::*;

    /// 路由表必须能在 axum 0.8 下构建成功。
    /// 旧式 `:id` 写法会在建表时 panic，而 release 档 panic=abort，会直接终止整个应用。
    #[test]
    fn route_table_builds() {
        let _router: Router<LanCtx> = routes();
    }

    #[test]
    fn normalize_target_fills_scheme() {
        assert_eq!(normalize_target("192.168.1.5:12345"), "http://192.168.1.5:12345");
        assert_eq!(normalize_target(" http://a.b "), "http://a.b");
        assert_eq!(normalize_target("https://a.b"), "https://a.b");
        assert_eq!(normalize_target("   "), "");
    }

    /// 收到的时间戳前缀不能让按文件名拉取失配。
    #[test]
    fn file_name_matches_timestamped_copy() {
        assert!(file_name_matches("1797848274873-pp-perf-test.bin", "pp-perf-test.bin"));
        assert!(file_name_matches("pp-perf-test.bin", "pp-perf-test.bin"));
        assert!(!file_name_matches("pp-perf-test.bin", "other.bin"));
        assert!(!file_name_matches("xpp-perf-test.bin", "pp-perf-test.bin"));
    }

    #[test]
    fn file_name_matches_numbered_copy() {
        assert!(file_name_matches("photo (2).png", "photo.png"));
        assert!(file_name_matches("photo (10).png", "photo.png"));
        assert!(!file_name_matches("photo (2).png", "other.png"));
        assert!(file_name_matches("backup (3)", "backup"));
    }

    #[test]
    fn unique_dest_keeps_original_name() {
        let dir = std::env::temp_dir().join(format!("pp-unique-{}", now()));
        std::fs::create_dir_all(&dir).unwrap();
        let first = unique_dest(&dir, "photo.png");
        assert_eq!(first.file_name().unwrap().to_str().unwrap(), "photo.png");
        std::fs::write(&first, b"x").unwrap();
        let second = unique_dest(&dir, "photo.png");
        assert_eq!(second.file_name().unwrap().to_str().unwrap(), "photo (2).png");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sanitize_name_strips_illegal_chars() {
        let safe = sanitize_name(r#"a/b\c:d*e?f"g<h>i|j"#);
        assert!(!safe.contains('/') && !safe.contains('\\') && !safe.contains(':'));
        assert!(!safe.contains('*') && !safe.contains('?') && !safe.contains('"'));
        assert!(safe.starts_with('a'));
    }

    #[test]
    fn sanitize_name_keeps_spaces_and_chinese() {
        assert_eq!(sanitize_name("手机截图 2026-12-21.png"), "手机截图 2026-12-21.png");
        assert_eq!(sanitize_name("会议纪要（终版）.pdf"), "会议纪要（终版）.pdf");
        assert_eq!(sanitize_name("  "), "file");
    }

    #[test]
    fn friendly_name_replaces_hash_and_generic_names() {
        // 手机浏览器复制的图片：64 位哈希 → 手机图片.webp
        assert_eq!(
            friendly_incoming_name(
                "ffeb3abe876c1d49fa07935e1866aa7fa839a095f8c6e836bb8521d6284ed899.webp"
            ),
            "手机图片.webp"
        );
        assert_eq!(friendly_incoming_name("5a499fb2d7eb97f4b5972ef7f61168e7234a825dd878a10087035cc4f2ce4be8.webp"), "手机图片.webp");
        assert_eq!(friendly_incoming_name("1797854093418.mp4"), "手机视频.mp4");
        assert_eq!(friendly_incoming_name("image.png"), "手机图片.png");
        assert_eq!(friendly_incoming_name("blob"), "手机文件");
        assert_eq!(friendly_incoming_name("deadbeefdeadbeefdeadbeefdeadbeef.pdf"), "手机文件.pdf");
    }

    #[test]
    fn friendly_name_keeps_meaningful_names() {
        assert_eq!(friendly_incoming_name("手机截图 2026-12-21.png"), "手机截图 2026-12-21.png");
        assert_eq!(friendly_incoming_name("报告.pdf"), "报告.pdf");
        assert_eq!(friendly_incoming_name("IMG_20261221_210533.jpg"), "IMG_20261221_210533.jpg");
        assert_eq!(friendly_incoming_name("v0.1.74.zip"), "v0.1.74.zip");
    }
}
