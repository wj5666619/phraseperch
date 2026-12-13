use crate::models::{ClipboardEntry, Settings};
use rusqlite::Connection;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

pub struct AppState {
    pub db: Mutex<Connection>,
    pub data_dir: PathBuf,
    pub settings: Mutex<Settings>,
    /// 最近采集内容，用于去重
    pub recent: Mutex<Vec<String>>,
    /// 上一次采集到的剪贴板内容快照指纹；内容未变化时跳过重复入库（与去重开关解耦）
    pub last_snapshot: Mutex<Option<String>>,
    /// 未启用持久化时，仅驻留会话内存的条目（id 为负数，不落盘）
    pub memory_entries: Mutex<Vec<ClipboardEntry>>,
    /// 顺序粘贴队列（后端持有，供全局热键逐条粘贴）
    pub queue: Mutex<Vec<ClipboardEntry>>,
    /// 外部编辑器临时文件监听：条目 id → (临时文件路径, 取消令牌)
    pub external: Mutex<HashMap<i64, (PathBuf, Arc<AtomicBool>)>>,
    /// 解锁后驻留内存的口令派生密钥（32B）；未解锁为 None
    pub secret: Mutex<Option<[u8; 32]>>,
}
