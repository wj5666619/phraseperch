use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

/// 当前 Unix 毫秒时间戳（标准库实现，避免引入 chrono）。
pub fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// 一条剪贴历史记录
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipboardEntry {
    pub id: i64,
    pub content_type: String,
    pub content: String,
    #[serde(default)]
    pub html_content: Option<String>,
    #[serde(default)]
    pub source_app: String,
    #[serde(default)]
    pub source_app_path: Option<String>,
    #[serde(default)]
    pub thumbnail: Option<String>,
    pub timestamp: i64,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub last_used_at: i64,
    #[serde(default)]
    pub sort_at: i64,
    pub preview: String,
    pub is_pinned: bool,
    #[serde(default)]
    pub is_favorite: bool,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub use_count: i32,
}

/// 应用设置（本地持久化到 JSON）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default = "default_hotkey")]
    pub hotkey: String,
    #[serde(default = "default_sequential_hotkey")]
    pub sequential_hotkey: String,
    #[serde(default = "default_plain_hotkey")]
    pub plain_paste_hotkey: String,
    #[serde(default = "default_search_hotkey")]
    pub search_hotkey: String,
    #[serde(default = "default_true")]
    pub deduplicate: bool,
    #[serde(default)]
    pub persistent_limit_enabled: bool,
    #[serde(default = "default_limit")]
    pub persistent_limit: i64,
    #[serde(default = "default_true")]
    pub capture_files: bool,
    #[serde(default = "default_true")]
    pub capture_rich_text: bool,
    #[serde(default = "default_true")]
    pub privacy_protection: bool,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_color_mode")]
    pub color_mode: String,
    #[serde(default = "default_language")]
    pub language: String,
    #[serde(default = "default_quick_paste")]
    pub quick_paste_modifier: String,
    #[serde(default)]
    pub delete_after_paste: bool,
    #[serde(default = "default_true")]
    pub move_to_top_after_paste: bool,
    #[serde(default)]
    pub start_minimized: bool,
    #[serde(default)]
    pub autostart: bool,
    /// 窗口背景透明度 0.30–1.00
    #[serde(default = "default_bg_opacity")]
    pub background_opacity: f64,
    /// 隐藏系统托盘图标（仍可通过全局热键唤起主窗口）
    #[serde(default)]
    pub hide_tray_icon: bool,
    /// 边缘停靠：贴边收缩为窄条，鼠标靠近呼出
    #[serde(default)]
    pub edge_docking: bool,
    /// 不采集的前台进程名（可执行名，小写，可不带 .exe）
    #[serde(default)]
    pub ignore_apps: Vec<String>,
    /// 标签名（小写）→ 覆盖配色 hex；缺省时按哈希自动配色
    #[serde(default)]
    pub tag_colors: std::collections::HashMap<String, String>,
    /// 复制/粘贴成功时播放短提示音
    #[serde(default = "default_true")]
    pub sound_feedback: bool,
    /// 紧凑模式：压缩卡片间距与行距
    #[serde(default)]
    pub compact_mode: bool,
    /// 列表字号档位：0 小 / 1 中 / 2 大
    #[serde(default = "default_font_size")]
    pub font_size: i32,
    /// 是否开启双栏详情视图（false 时详情不侧栏展开）
    #[serde(default = "default_true")]
    pub split_view: bool,
    /// 点击卡片仅复制，不进入详情选中
    #[serde(default)]
    pub click_copy_only: bool,
    /// 自定义背景图文件绝对路径（空 = 无背景图）
    #[serde(default)]
    pub custom_background: String,
    /// 历史保留天数（0 = 不过期；非置顶条目超期清理）
    #[serde(default)]
    pub cleanup_days: i64,
}

fn default_true() -> bool {
    true
}
fn default_hotkey() -> String {
    "Alt+Space".to_string()
}
fn default_sequential_hotkey() -> String {
    "Alt+S".to_string()
}
fn default_plain_hotkey() -> String {
    "Alt+V".to_string()
}
fn default_search_hotkey() -> String {
    "Alt+F".to_string()
}
fn default_limit() -> i64 {
    500
}
fn default_theme() -> String {
    "glass".to_string()
}
fn default_color_mode() -> String {
    "auto".to_string()
}
fn default_language() -> String {
    "zh".to_string()
}
fn default_quick_paste() -> String {
    "alt".to_string()
}
fn default_bg_opacity() -> f64 {
    0.72
}
fn default_font_size() -> i32 {
    1
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            hotkey: default_hotkey(),
            sequential_hotkey: default_sequential_hotkey(),
            plain_paste_hotkey: default_plain_hotkey(),
            search_hotkey: default_search_hotkey(),
            deduplicate: true,
            persistent_limit_enabled: false,
            persistent_limit: default_limit(),
            capture_files: true,
            capture_rich_text: true,
            privacy_protection: true,
            theme: default_theme(),
            color_mode: default_color_mode(),
            language: default_language(),
            quick_paste_modifier: default_quick_paste(),
            delete_after_paste: false,
            move_to_top_after_paste: true,
            start_minimized: false,
            autostart: false,
            background_opacity: default_bg_opacity(),
            hide_tray_icon: false,
            edge_docking: false,
            ignore_apps: Vec::new(),
            tag_colors: std::collections::HashMap::new(),
            sound_feedback: true,
            compact_mode: false,
            font_size: default_font_size(),
            split_view: true,
            click_copy_only: false,
            custom_background: String::new(),
            cleanup_days: 0,
        }
    }
}
