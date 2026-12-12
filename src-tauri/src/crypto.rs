//! R3 C 档：本地凭据口令加密（AES-256-GCM + PBKDF2-HMAC-SHA256）。
//!
//! 仅加密 WebDAV 账号密码、AI 密钥；条目历史内容不加密。口令经随机 salt
//! 派生 32 字节密钥，密钥只驻留内存，不落盘。落盘时凭据以 nonce+密文的
//! base64 blob 存储，未解锁时内存不保留明文。

use aes_gcm::{aead::Aead, Aes256Gcm, KeyInit, Nonce};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use pbkdf2::pbkdf2_hmac_array;
use serde::Serialize;
use sha2::Sha256;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::State;

use crate::models::Settings;
use crate::state::AppState;

const ITERATIONS: u32 = 100_000;
const NONCE_LEN: usize = 12;
/// 口令校验串：用派生密钥加密后存 verifier，解锁时解密比对。
const VERIFY_PLAIN: &str = "phraseperch::verify";

/// 条目密文前缀：`enc1:` + base64(nonce || ciphertext)，用于识别既有明文 / 密文。
const ENTRY_PREFIX: &str = "enc1:";

/// 运行时密钥槽（口令派生 32B 密钥，拷贝驻留内存）；未解锁为 None。
static RUNTIME_KEY: Mutex<Option<[u8; 32]>> = Mutex::new(None);
/// 条目落库加密开关（与凭据加密开关解耦，由 settings.encrypt_enabled 驱动）。
static ENTRIES_ENABLED: AtomicBool = AtomicBool::new(false);

/// 同步运行时加密槽：密钥（拷贝）与条目加密开关。
pub(crate) fn sync_runtime(key: Option<[u8; 32]>, entries_enabled: bool) {
    *RUNTIME_KEY.lock().unwrap() = key;
    ENTRIES_ENABLED.store(entries_enabled, Ordering::Relaxed);
}

/// 读取运行时密钥拷贝；未解锁返回 None。
pub(crate) fn runtime_key() -> Option<[u8; 32]> {
    *RUNTIME_KEY.lock().unwrap()
}

/// 条目落库加密是否启用。
pub(crate) fn entries_encryption_enabled() -> bool {
    ENTRIES_ENABLED.load(Ordering::Relaxed)
}

/// 判断条目内容是否为已加密密文。
pub(crate) fn is_entry_encrypted(v: &str) -> bool {
    v.starts_with(ENTRY_PREFIX)
}

/// 明文 → `enc1:` + base64(nonce || ciphertext)。
pub(crate) fn seal_entry(key: &[u8; 32], plain: &str) -> String {
    format!("{}{}", ENTRY_PREFIX, seal(key, plain))
}

/// 解密条目密文；非本模块密文或口令错误时返回错误。
pub(crate) fn open_entry(key: &[u8; 32], blob: &str) -> Result<String, String> {
    let b = blob
        .strip_prefix(ENTRY_PREFIX)
        .ok_or_else(|| "非条目密文".to_string())?;
    open(key, b)
}

fn derive_key(password: &str, salt: &[u8]) -> [u8; 32] {
    pbkdf2_hmac_array::<Sha256, 32>(password.as_bytes(), salt, ITERATIONS)
}

/// 明文 → base64(nonce || ciphertext)。
fn seal(key: &[u8; 32], plaintext: &str) -> String {
    let cipher = Aes256Gcm::new_from_slice(key).expect("AES-256 key");
    let nonce_uuid = uuid::Uuid::new_v4();
    let nonce = Nonce::from_slice(&nonce_uuid.as_bytes()[..NONCE_LEN]);
    let ct = cipher.encrypt(nonce, plaintext.as_bytes()).unwrap_or_default();
    let mut blob = nonce_uuid.as_bytes()[..NONCE_LEN].to_vec();
    blob.extend(ct);
    STANDARD.encode(blob)
}

/// base64(nonce || ciphertext) → 明文。
fn open(key: &[u8; 32], blob: &str) -> Result<String, String> {
    let bytes = STANDARD
        .decode(blob)
        .map_err(|_| "凭据密文损坏".to_string())?;
    if bytes.len() <= NONCE_LEN {
        return Err("凭据密文过短".to_string());
    }
    let (nonce_b, ct) = bytes.split_at(NONCE_LEN);
    let cipher = Aes256Gcm::new_from_slice(key).expect("AES-256 key");
    let nonce = Nonce::from_slice(nonce_b);
    let pt = cipher
        .decrypt(nonce, ct)
        .map_err(|_| "口令不正确或凭据已损坏".to_string())?;
    String::from_utf8(pt).map_err(|_| "凭据非 UTF-8".to_string())
}

/// 把内存中的明文凭据加密为密文副本（用于落盘）。
pub(crate) fn seal_secrets(s: &mut Settings, key: &[u8; 32]) {
    s.sync_username = seal(key, &s.sync_username);
    s.sync_password = seal(key, &s.sync_password);
}

/// 把落盘密文凭据解密回内存明文；空字段保持空。
pub(crate) fn open_secrets(s: &mut Settings, key: &[u8; 32]) {
    if !s.sync_username.is_empty() {
        if let Ok(v) = open(key, &s.sync_username) {
            s.sync_username = v;
        }
    }
    if !s.sync_password.is_empty() {
        if let Ok(v) = open(key, &s.sync_password) {
            s.sync_password = v;
        }
    }
}

/// 凭据加密已启用但当前处于锁定状态（密钥未载入内存）。
pub(crate) fn is_locked(state: &AppState) -> bool {
    let s = state.settings.lock().unwrap();
    s.enc_enabled && state.secret.lock().unwrap().is_none()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EncStatus {
    pub enabled: bool,
    pub unlocked: bool,
}

/// 查询凭据加密是否启用、当前是否已解锁。
#[tauri::command]
pub fn encryption_status(state: State<'_, Arc<AppState>>) -> EncStatus {
    let s = state.settings.lock().unwrap();
    let unlocked = state.secret.lock().unwrap().is_some();
    EncStatus {
        enabled: s.enc_enabled,
        unlocked,
    }
}

/// 首次设置口令并启用凭据加密。
#[tauri::command]
pub fn setup_encryption(
    state: State<'_, Arc<AppState>>,
    password: String,
) -> Result<(), String> {
    if password.is_empty() {
        return Err("口令不能为空".to_string());
    }
    let mut s = state.settings.lock().unwrap();
    if s.enc_enabled {
        return Err("凭据加密已启用".to_string());
    }

    let salt = uuid::Uuid::new_v4();
    let key = derive_key(&password, salt.as_bytes());
    let verifier = seal(&key, VERIFY_PLAIN);
    seal_secrets(&mut s, &key);
    s.enc_enabled = true;
    s.enc_salt = STANDARD.encode(salt.as_bytes());
    s.enc_verifier = verifier;
    drop(s);

    let disk = state.settings.lock().unwrap().clone();
    crate::settings::save(&state.data_dir, &disk)?;

    *state.secret.lock().unwrap() = Some(key);
    let mut mem = state.settings.lock().unwrap();
    open_secrets(&mut mem, &key);
    sync_runtime(Some(key), mem.encrypt_enabled);
    Ok(())
}

/// 解锁：校验口令并把派生密钥载入内存，解密凭据。
#[tauri::command]
pub fn unlock(state: State<'_, Arc<AppState>>, password: String) -> Result<bool, String> {
    let s = state.settings.lock().unwrap();
    if !s.enc_enabled {
        return Ok(true);
    }
    let salt = STANDARD
        .decode(&s.enc_salt)
        .map_err(|_| "口令校验数据损坏".to_string())?;
    let key = derive_key(&password, &salt);
    if open(&key, &s.enc_verifier)? != VERIFY_PLAIN {
        return Err("口令不正确".to_string());
    }
    drop(s);

    let mut mem = state.settings.lock().unwrap();
    open_secrets(&mut mem, &key);
    *state.secret.lock().unwrap() = Some(key);
    sync_runtime(Some(key), mem.encrypt_enabled);
    Ok(true)
}

/// 锁定：清空内存密钥与明文凭据。
#[tauri::command]
pub fn lock(state: State<'_, Arc<AppState>>) {
    *state.secret.lock().unwrap() = None;
    let mut mem = state.settings.lock().unwrap();
    mem.sync_username = String::new();
    mem.sync_password = String::new();
    sync_runtime(None, false);
}

/// 修改口令：校验旧口令后重新派生并加密凭据。
#[tauri::command]
pub fn change_encryption_password(
    state: State<'_, Arc<AppState>>,
    old_password: String,
    new_password: String,
) -> Result<(), String> {
    if new_password.is_empty() {
        return Err("新口令不能为空".to_string());
    }
    let mut s = state.settings.lock().unwrap();
    let salt = STANDARD
        .decode(&s.enc_salt)
        .map_err(|_| "口令校验数据损坏".to_string())?;
    let old_key = derive_key(&old_password, &salt);
    if open(&old_key, &s.enc_verifier)? != VERIFY_PLAIN {
        return Err("旧口令不正确".to_string());
    }

    let new_salt = uuid::Uuid::new_v4();
    let new_key = derive_key(&new_password, new_salt.as_bytes());
    let verifier = seal(&new_key, VERIFY_PLAIN);
    seal_secrets(&mut s, &new_key);
    s.enc_salt = STANDARD.encode(new_salt.as_bytes());
    s.enc_verifier = verifier;
    drop(s);

    let disk = state.settings.lock().unwrap().clone();
    crate::settings::save(&state.data_dir, &disk)?;
    *state.secret.lock().unwrap() = Some(new_key);
    let mut mem = state.settings.lock().unwrap();
    open_secrets(&mut mem, &new_key);
    sync_runtime(Some(new_key), mem.encrypt_enabled);
    Ok(())
}

/// 忘记口令：清除加密配置与全部已保存凭据（不可恢复）。
#[tauri::command]
pub fn reset_encryption(state: State<'_, Arc<AppState>>) -> Result<(), String> {
    let mut s = state.settings.lock().unwrap();
    s.enc_enabled = false;
    s.enc_salt = String::new();
    s.enc_verifier = String::new();
    s.sync_username = String::new();
    s.sync_password = String::new();
    drop(s);

    let disk = state.settings.lock().unwrap().clone();
    crate::settings::save(&state.data_dir, &disk)?;
    *state.secret.lock().unwrap() = None;
    sync_runtime(None, false);
    Ok(())
}
