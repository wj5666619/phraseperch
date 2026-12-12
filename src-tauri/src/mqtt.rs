//! MQTT 跨端通知通道（③-1）。
//!
//! 本通道只承担「变更通知」：本机新条目入库后向共享主题广播 notice 帧；
//! 收到其他端 notice 后触发本地 WebDAV 并入。条目内容经 WebDAV 同步搬运，
//! 条目直推与 E2E 端到端加密在④档落地。

use crate::settings;
use crate::state::AppState;
use rumqttc::{AsyncClient, Event, Incoming, MqttOptions, QoS, TlsConfiguration, Transport};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, State};

/// 当前是否已与 broker 建立连接。
static CONNECTED: AtomicBool = AtomicBool::new(false);
/// 可复用的发布客户端（AsyncClient 可 Clone）。
static PUBLISHER: Mutex<Option<AsyncClient>> = Mutex::new(None);

const MAX_PACKET: usize = 1024 * 1024;

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MqttStatus {
    pub connected: bool,
    pub enabled: bool,
}

#[tauri::command]
pub fn mqtt_status(state: State<'_, Arc<AppState>>) -> MqttStatus {
    let enabled = state.settings.lock().map(|s| s.mqtt_enabled).unwrap_or(false);
    MqttStatus {
        connected: CONNECTED.load(Ordering::Relaxed),
        enabled,
    }
}

/// 补全本机设备标识与默认主题；首次生成后持久化到 settings.json。
fn ensure_identity(state: &Arc<AppState>) {
    let mut changed = false;
    {
        let mut s = state.settings.lock().unwrap();
        if s.device_id.is_empty() {
            s.device_id = uuid::Uuid::new_v4().simple().to_string();
            changed = true;
        }
        if s.mqtt_topic.is_empty() {
            let prefix: String = s.device_id.chars().take(8).collect();
            s.mqtt_topic = format!("phraseperch/{prefix}");
            changed = true;
        }
    }
    if changed {
        let s = state.settings.lock().unwrap().clone();
        let _ = settings::save(&state.data_dir, &s);
    }
}

/// 构建 rustls 客户端配置（内置 webpki 根证书，不依赖系统证书库）。
fn tls_client_config() -> Arc<rustls::ClientConfig> {
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let provider = rustls::crypto::ring::default_provider();
    let config = rustls::ClientConfig::builder_with_provider(provider.into())
        .with_safe_default_protocol_versions()
        .expect("rustls 默认协议版本")
        .with_root_certificates(roots)
        .with_no_client_auth();
    Arc::new(config)
}

/// 根据设置构造 MQTT 连接选项；未启用或主机为空时返回 None。
fn build_options(state: &Arc<AppState>) -> Option<(MqttOptions, String)> {
    let s = state.settings.lock().unwrap().clone();
    if !s.mqtt_enabled || s.mqtt_server.trim().is_empty() {
        return None;
    }
    let host = s.mqtt_server.trim().to_string();
    let port = s.mqtt_port.clamp(1, 65535) as u16;
    let client_id = format!("pp-{}", s.device_id);

    let mut options = MqttOptions::new(client_id, host, port);
    if !s.mqtt_username.is_empty() {
        options.set_credentials(s.mqtt_username.clone(), s.mqtt_password.clone());
    }
    options.set_keep_alive(Duration::from_secs(30));
    options.set_max_packet_size(MAX_PACKET, MAX_PACKET);

    match s.mqtt_protocol.as_str() {
        "mqtts" => {
            options.set_transport(Transport::tls_with_config(TlsConfiguration::Rustls(
                tls_client_config(),
            )));
        }
        "wss" => {
            options.set_transport(Transport::wss_with_config(TlsConfiguration::Rustls(
                tls_client_config(),
            )));
        }
        // mqtt：默认 TCP 明文传输，不显式设置 transport。
        _ => {}
    }

    Some((options, s.mqtt_topic))
}

/// 处理一条远端发布的消息：目前仅识别 notice 帧，触发本地 WebDAV 并入。
fn handle_publish(state: &Arc<AppState>, app: &AppHandle, payload: &[u8]) {
    let Ok(text) = std::str::from_utf8(payload) else {
        return;
    };
    let value: serde_json::Value = match serde_json::from_str(text) {
        Ok(v) => v,
        Err(_) => return,
    };
    if value.get("kind").and_then(|k| k.as_str()) != Some("notice") {
        // 条目直推帧（clip）待④档随 E2E 解密一并落地。
        return;
    }
    let my_device = state.settings.lock().unwrap().device_id.clone();
    let peer_device = value.get("device").and_then(|d| d.as_str()).unwrap_or("");
    if peer_device == my_device {
        return;
    }

    let notify = state.settings.lock().unwrap().mqtt_notify;
    let report = tauri::async_runtime::block_on(crate::sync::trigger_remote_sync(state));
    match report {
        Ok(r) if r.imported > 0 && notify => {
            let body = format!("已从其他设备并入 {} 条", r.imported);
            crate::notify::show(state, app, "MQTT 同步", &body);
        }
        Ok(_) => {}
        Err(e) => {
            let _ = app.emit("sync-error", e);
        }
    }
}

/// 后台主循环：未启用则轮询等待；启用则建连、订阅、监听，断线退避重连。
pub fn spawn_mqtt(app: AppHandle, state: Arc<AppState>) {
    tauri::async_runtime::spawn(async move {
        loop {
            let enabled = state.settings.lock().map(|s| s.mqtt_enabled).unwrap_or(false);
            if !enabled {
                set_connected(false);
                clear_publisher();
                tokio::time::sleep(Duration::from_secs(5)).await;
                continue;
            }
            ensure_identity(&state);
            let Some((options, topic)) = build_options(&state) else {
                tokio::time::sleep(Duration::from_secs(5)).await;
                continue;
            };

            let (client, mut eventloop) = AsyncClient::new(options, 10);
            if client.subscribe(topic.clone(), QoS::AtLeastOnce).await.is_err() {
                set_connected(false);
                clear_publisher();
                tokio::time::sleep(Duration::from_secs(2)).await;
                continue;
            }
            {
                let mut guard = PUBLISHER.lock().unwrap();
                *guard = Some(client.clone());
            }
            set_connected(true);
            let _ = app.emit("mqtt-status", MqttStatus { connected: true, enabled: true });

            // 事件循环：收到消息并入本地；出错或断开后跳出重连。
            let mut should_retry = true;
            while should_retry {
                match eventloop.poll().await {
                    Ok(Event::Incoming(Incoming::Publish(p))) => {
                        handle_publish(&state, &app, &p.payload);
                    }
                    Ok(Event::Incoming(Incoming::ConnAck(_))) => {
                        set_connected(true);
                    }
                    Ok(_) => {}
                    Err(_) => {
                        should_retry = false;
                    }
                }
            }

            set_connected(false);
            clear_publisher();
            let _ = app.emit(
                "mqtt-status",
                MqttStatus { connected: false, enabled: true },
            );
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    });
}

/// 本地新条目入库后广播一条 notice 帧（异步 fire-and-forget）。
pub fn publish_notice(state: &Arc<AppState>) {
    let client = match PUBLISHER.lock().unwrap().clone() {
        Some(c) => c,
        None => return,
    };
    let s = state.settings.lock().unwrap().clone();
    if !s.mqtt_enabled {
        return;
    }
    let payload = serde_json::json!({
        "kind": "notice",
        "device": s.device_id,
        "at": crate::models::now_millis(),
    });
    let topic = s.mqtt_topic;
    tauri::async_runtime::spawn(async move {
        let _ = client
            .publish(topic, QoS::AtLeastOnce, false, payload.to_string())
            .await;
    });
}

/// 显式重连：断开当前客户端，事件循环按最新设置重建连接。
/// 停止仍由 `mqtt_enabled` 开关控制（关闭后循环自动断开并等待）。
#[tauri::command]
pub fn mqtt_reconnect() -> Result<(), String> {
    if let Ok(guard) = PUBLISHER.lock() {
        if let Some(client) = guard.as_ref() {
            let _ = client.disconnect();
        }
    }
    set_connected(false);
    Ok(())
}

fn set_connected(v: bool) {
    CONNECTED.store(v, Ordering::Relaxed);
}

fn clear_publisher() {
    if let Ok(mut guard) = PUBLISHER.lock() {
        *guard = None;
    }
}
