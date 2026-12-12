//! 局域网互传通道（③-2 首版）。
//!
//! 本机启动一个 axum HTTP/WebSocket 服务：同一局域网内的设备可经
//! `POST /send_text` 发送文本、`POST /upload` 上传文件，服务端去重后并入本地剪贴板。
//! 在线设备经 `/ws` 接入并上报名称，服务端维护在线列表。
//!
//! 配对令牌/局域网密钥加密、配置分享二维码、浏览器内嵌页面与批量打包后置④档。

use crate::db;
use crate::models::{self, ClipboardEntry};
use crate::state::AppState;
use axum::{
    extract::{Multipart, State as AxumState, WebSocketUpgrade},
    http::StatusCode,
    routing::{get, post},
    Json, Router,
};
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;
use tokio::net::TcpListener;
use tokio::sync::watch;
use tokio::task::JoinHandle;

const MAX_HISTORY: usize = 500;
const PREVIEW_LEN: usize = 200;

static ACTIVE: AtomicBool = AtomicBool::new(false);
static PORT: AtomicI32 = AtomicI32::new(0);
static ONLINE: OnceLock<Mutex<HashMap<String, DeviceInfo>>> = OnceLock::new();
static HISTORY: OnceLock<Mutex<Vec<LanMessage>>> = OnceLock::new();
static NEXT_ID: AtomicU64 = AtomicU64::new(1);
static SERVER: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);
static SHUTDOWN: Mutex<Option<watch::Sender<bool>>> = Mutex::new(None);

fn online_map() -> &'static Mutex<HashMap<String, DeviceInfo>> {
    ONLINE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn history() -> &'static Mutex<Vec<LanMessage>> {
    HISTORY.get_or_init(|| Mutex::new(Vec::new()))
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
}

#[derive(Debug, Clone, serde::Deserialize)]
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
    let mut guard = history().lock().unwrap();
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

fn save_dir(state: &Arc<AppState>) -> PathBuf {
    let s = state.settings.lock().unwrap();
    let dir = s.lan_save_dir.trim().to_string();
    drop(s);
    if dir.is_empty() {
        state.data_dir.join("transfers")
    } else {
        PathBuf::from(dir)
    }
}

fn build_text_entry(content: &str, source: &str) -> ClipboardEntry {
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
    }
}

fn build_file_entry(file_path: &str, source: &str) -> ClipboardEntry {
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
        let conn = ctx.state.db.lock().unwrap();
        let dup = db::exists(&conn, "text", &content).unwrap_or(false);
        if !dup {
            let entry = build_text_entry(&content, &sender_name);
            inserted = db::insert_entry(&conn, &entry).is_ok();
        }
    }
    push_history(msg.clone());

    let notify = ctx.state.settings.lock().unwrap().lan_notify;
    if inserted && notify {
        crate::notify::show(&ctx.state, &ctx.app, "局域网互传", &format!("收到来自 {} 的文本", sender_name));
    }
    msg
}

/// 接收 multipart 文件，落盘到保存目录后并入本地。
async fn ingest_upload(
    ctx: &LanCtx,
    multipart: &mut Multipart,
) -> Result<LanMessage, String> {
    let dir = save_dir(&ctx.state);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;

    let mut sender_name = "局域网设备".to_string();
    let mut file_path: Option<PathBuf> = None;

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
        let file_name = field
            .file_name()
            .map(|n| n.to_string())
            .unwrap_or_else(|| format!("file-{}", now()));
        let bytes = field.bytes().await.map_err(|e| e.to_string())?;
        let safe = sanitize_name(&file_name);
        let dest = dir.join(format!("{}-{}", now(), safe));
        std::fs::write(&dest, &bytes).map_err(|e| e.to_string())?;
        file_path = Some(dest);
    }

    let Some(path) = file_path else {
        return Err("未收到文件字段".to_string());
    };
    let path_str = path.to_string_lossy().to_string();

    let mut inserted = false;
    {
        let conn = ctx.state.db.lock().unwrap();
        let dup = db::exists(&conn, "file", &path_str).unwrap_or(false);
        if !dup {
            let entry = build_file_entry(&path_str, &sender_name);
            inserted = db::insert_entry(&conn, &entry).is_ok();
        }
    }

    let msg = LanMessage {
        id: next_id(),
        direction: "in".to_string(),
        msg_type: "file".to_string(),
        content: path_str.clone(),
        timestamp: now(),
        sender_id: uuid::Uuid::new_v4().simple().to_string(),
        sender_name: sender_name.clone(),
        file_path: Some(path_str),
    };
    push_history(msg.clone());

    let notify = ctx.state.settings.lock().unwrap().lan_notify;
    if inserted && notify {
        crate::notify::show(&ctx.state, &ctx.app, "局域网互传", &format!("收到来自 {} 的文件", sender_name));
    }
    Ok(msg)
}

fn sanitize_name(name: &str) -> String {
    name.chars()
        .map(|c| if c.is_alphanumeric() || c == '.' || c == '-' || c == '_' { c } else { '_' })
        .collect()
}

// ---- HTTP handlers ----

async fn status_handler(AxumState(ctx): AxumState<LanCtx>) -> Json<LanStatus> {
    let save_dir = save_dir(&ctx.state);
    let online = online_map().lock().unwrap().len();
    Json(LanStatus {
        enabled: ACTIVE.load(Ordering::Relaxed),
        port: PORT.load(Ordering::Relaxed),
        ip: local_ip(),
        online,
        save_dir: save_dir.to_string_lossy().to_string(),
    })
}

async fn send_text_handler(
    AxumState(ctx): AxumState<LanCtx>,
    Json(payload): Json<TextPayload>,
) -> Json<LanMessage> {
    Json(ingest_text(&ctx, payload))
}

async fn upload_handler(
    AxumState(ctx): AxumState<LanCtx>,
    mut multipart: Multipart,
) -> Result<Json<LanMessage>, (StatusCode, String)> {
    match ingest_upload(&ctx, &mut multipart).await {
        Ok(msg) => Ok(Json(msg)),
        Err(e) => Err((StatusCode::BAD_REQUEST, e)),
    }
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    AxumState(ctx): AxumState<LanCtx>,
) -> axum::response::Response {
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
        let mut online = online_map().lock().unwrap();
        online.insert(
            device_id.clone(),
            DeviceInfo {
                id: device_id.clone(),
                name,
                last_seen: now(),
            },
        );
    }

    while let Some(Ok(msg)) = socket.recv().await {
        if let axum::extract::ws::Message::Text(text) = msg {
            if let Ok(p) = serde_json::from_str::<TextPayload>(&text) {
                let _ = ingest_text(&ctx, p);
            }
            if let Some(mut online) = online_map().lock().ok() {
                if let Some(d) = online.get_mut(&device_id) {
                    d.last_seen = now();
                }
            }
        }
    }
    online_map().lock().unwrap().remove(&device_id);
}

// ---- 服务启停 ----

fn build_router(state: Arc<AppState>, app: AppHandle) -> Router {
    let ctx = LanCtx { state, app };
    Router::new()
        .route("/status", get(status_handler))
        .route("/send_text", post(send_text_handler))
        .route("/upload", post(upload_handler))
        .route("/ws", get(ws_handler))
        .with_state(ctx)
}

/// 启动局域网服务；返回实际监听端口。
pub async fn lan_start(app: AppHandle, state: Arc<AppState>) -> Result<i32, String> {
    if ACTIVE.load(Ordering::Relaxed) {
        return Ok(PORT.load(Ordering::Relaxed));
    }
    let port = state.settings.lock().unwrap().lan_port.clamp(1, 65535);
    let listener = TcpListener::bind(("0.0.0.0", port as u16))
        .await
        .map_err(|e| format!("绑定端口 {port} 失败：{e}"))?;
    let actual = listener
        .local_addr()
        .map(|a| a.port() as i32)
        .unwrap_or(port);

    let (tx, _rx) = watch::channel(false);
    let router = build_router(state, app);
    let handle = tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });

    *SERVER.lock().unwrap() = Some(handle);
    *SHUTDOWN.lock().unwrap() = Some(tx);
    PORT.store(actual, Ordering::Relaxed);
    ACTIVE.store(true, Ordering::Relaxed);
    Ok(actual)
}

/// 停止局域网服务。
pub fn lan_stop() {
    if let Some(tx) = SHUTDOWN.lock().unwrap().take() {
        let _ = tx.send(true);
    }
    if let Some(handle) = SERVER.lock().unwrap().take() {
        handle.abort();
    }
    ACTIVE.store(false, Ordering::Relaxed);
    PORT.store(0, Ordering::Relaxed);
    online_map().lock().unwrap().clear();
}

#[tauri::command]
pub async fn lan_status(state: tauri::State<'_, Arc<AppState>>) -> Result<LanStatus, String> {
    let save_dir = save_dir(&state);
    Ok(LanStatus {
        enabled: ACTIVE.load(Ordering::Relaxed),
        port: PORT.load(Ordering::Relaxed),
        ip: local_ip(),
        online: online_map().lock().unwrap().len(),
        save_dir: save_dir.to_string_lossy().to_string(),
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
    history().lock().unwrap().clone()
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

/// 应用内发送文本到远端（首版：仅写本地历史，不重复入库；WS 广播待补）。
#[tauri::command]
pub fn lan_send_text(content: String) -> LanMessage {
    let msg = LanMessage {
        id: next_id(),
        direction: "out".to_string(),
        msg_type: "text".to_string(),
        content: content.clone(),
        timestamp: now(),
        sender_id: String::new(),
        sender_name: "本机".to_string(),
        file_path: None,
    };
    push_history(msg.clone());
    msg
}
