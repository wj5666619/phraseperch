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
    /// 内容是否为外部文件路径（file 条目、外部路径图片）
    #[serde(default)]
    pub is_external: bool,
    /// 置顶手动排序序号；置顶条目按此值降序排列，未置顶为 0
    #[serde(default)]
    pub pinned_order: i64,
    /// 瞬态字段（不落库）：关联文件在磁盘上是否仍存在
    #[serde(default)]
    pub file_preview_exists: bool,
    /// 瞬态字段（不落库）：来源可执行文件原生图标缓存 PNG 磁盘路径
    #[serde(default)]
    pub app_icon: Option<String>,
    /// 瞬态字段（不落库）：文件/视频条目系统关联类型图标缓存 PNG 路径
    #[serde(default)]
    pub file_icon: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub use_count: i32,
    /// 来源设备标识（本机 settings.device_id；跨端条目为对端设备 id）
    #[serde(default)]
    pub device_id: String,
    /// 来源设备名称（本机计算机名；跨端条目为对端设备名）
    #[serde(default)]
    pub device_name: String,
}

/// 按应用采集策略：可针对指定程序选择「不记录」或「记录并按规则脱敏」。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppCleanupPolicy {
    #[serde(default)]
    pub id: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// 可执行名 / 程序名（与 source_app 匹配）
    #[serde(default)]
    pub app_name: String,
    /// 进程全路径（与 source_app_path 匹配）
    #[serde(default)]
    pub app_path: String,
    /// ignore = 不记录；clean = 记录并按 cleanup_rules 脱敏
    #[serde(default = "default_policy_action")]
    pub action: String,
    /// 生效的内容类型；clean 动作时按类型过滤，ignore 动作不限制
    #[serde(default)]
    pub content_types: Vec<String>,
    /// 正则规则，命中片段整体掩码
    #[serde(default)]
    pub cleanup_rules: Vec<String>,
}

fn default_policy_action() -> String {
    "clean".to_string()
}

/// AI 配置档案：一组可切换的模型连接与思考参数。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiProfile {
    pub id: String,
    /// 档案显示名
    #[serde(default)]
    pub name: String,
    /// 提供方标识（none / openai-compatible / ollama，多协议后置）
    #[serde(default = "default_none")]
    pub provider: String,
    #[serde(default)]
    pub base_url: String,
    /// 档案内 API 密钥（随凭据加密落盘）
    #[serde(default)]
    pub api_key: String,
    #[serde(default)]
    pub model: String,
    /// 深度思考开关
    #[serde(default)]
    pub enable_thinking: bool,
    /// 推理强度：low / medium / high / 空（由模型决定）
    #[serde(default)]
    pub reasoning_effort: String,
    /// 思考 Token 上限（0 表示不限制）
    #[serde(default)]
    pub thinking_budget: i64,
}

impl Default for AiProfile {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            provider: default_none(),
            base_url: String::new(),
            api_key: String::new(),
            model: String::new(),
            enable_thinking: false,
            reasoning_effort: String::new(),
            thinking_budget: 0,
        }
    }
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
    /// 只复制不粘贴热键：把最近条目写入剪贴板，不执行粘贴注入（空 = 未绑定）
    #[serde(default)]
    pub copy_only_hotkey: String,
    #[serde(default = "default_true")]
    pub deduplicate: bool,
    #[serde(default = "default_true")]
    pub persistent: bool,
    #[serde(default)]
    pub persistent_limit_enabled: bool,
    #[serde(default = "default_limit")]
    pub persistent_limit: i64,
    #[serde(default)]
    pub light_mode_enabled: bool,
    #[serde(default = "default_light_idle")]
    pub light_mode_idle_minutes: i64,
    #[serde(default = "default_true")]
    pub capture_files: bool,
    #[serde(default = "default_true")]
    pub capture_rich_text: bool,
    #[serde(default = "default_true")]
    pub privacy_protection: bool,
    /// 脱敏：手机号
    #[serde(default = "default_true")]
    pub mask_phone: bool,
    /// 脱敏：邮箱
    #[serde(default = "default_true")]
    pub mask_email: bool,
    /// 脱敏：身份证号
    #[serde(default = "default_true")]
    pub mask_id_card: bool,
    /// 脱敏：URL 链接
    #[serde(default)]
    pub mask_url: bool,
    /// 脱敏：密钥 / 令牌（secret / token / api-key）
    #[serde(default)]
    pub mask_secret: bool,
    /// 脱敏：密码（password / pwd）
    #[serde(default)]
    pub mask_password: bool,
    /// 掩码保留的前缀位数
    #[serde(default = "default_mask_prefix")]
    pub mask_prefix_visible: i32,
    /// 掩码保留的后缀位数
    #[serde(default = "default_mask_suffix")]
    pub mask_suffix_visible: i32,
    /// 邮箱是否保留域名（false 时域名一并掩码）
    #[serde(default = "default_true")]
    pub mask_email_domain: bool,
    /// 左键点击粘贴模式：left_rich（富文本）/ left_plain（纯文本）
    #[serde(default = "default_click_paste_mode")]
    pub click_paste_mode: String,
    /// 粘贴注入方式：auto / ctrl_v / shift_insert / game_mode
    #[serde(default = "default_paste_method")]
    pub paste_method: String,
    /// 自定义敏感正则（命中片段整体掩码），条目为正则字符串
    #[serde(default)]
    pub custom_mask_patterns: Vec<String>,
    /// 是否在详情/列表中展示富文本 HTML 快照
    #[serde(default = "default_true")]
    pub show_rich_preview: bool,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_color_mode")]
    pub color_mode: String,
    /// 强调色配色盘（色板 id 或 `custom:#rrggbb`，空/default 用皮肤默认）
    #[serde(default)]
    pub accent_palette: String,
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
    /// 按应用采集策略（结构化，优先级高于简易忽略名单）
    #[serde(default)]
    pub app_cleanup_policies: Vec<AppCleanupPolicy>,
    /// 标签名（小写）→ 覆盖配色 hex；缺省时按哈希自动配色
    #[serde(default)]
    pub tag_colors: std::collections::HashMap<String, String>,
    /// 复制/粘贴成功时播放短提示音
    #[serde(default = "default_true")]
    pub sound_feedback: bool,
    /// 粘贴成功时也播放提示音（关闭后仅复制发声）
    #[serde(default = "default_true")]
    pub sound_paste: bool,
    /// 提示音音量 0.0–1.0
    #[serde(default = "default_sound_volume")]
    pub sound_volume: f64,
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
    /// 允许 ↑↓ 方向键在列表中选择条目
    #[serde(default = "default_true")]
    pub arrow_key_selection: bool,
    /// 主窗口呼出时跟随鼠标光标定位（关闭则居中）
    #[serde(default)]
    pub follow_mouse: bool,
    /// 顺序模式：新采集条目自动加入粘贴队列
    #[serde(default)]
    pub sequential_mode: bool,
    /// 系统通知总开关（队列就绪 / 错误等事件提示）
    #[serde(default = "default_true")]
    pub notify_enabled: bool,
    /// 更新渠道：stable / beta
    #[serde(default = "default_update_channel")]
    pub update_channel: String,
    /// 启动时自动检查更新
    #[serde(default)]
    pub auto_update_check: bool,
    /// 自定义背景图文件绝对路径（空 = 无背景图）
    #[serde(default)]
    pub custom_background: String,
    /// 历史保留天数（0 = 不过期；非置顶条目超期清理）
    #[serde(default)]
    pub cleanup_days: i64,
    /// 按内容类型绑定的打开程序：content_type → 可执行文件绝对路径；空则用系统默认
    #[serde(default)]
    pub app_overrides: std::collections::HashMap<String, String>,

    /// 列表/外观显示开关：是否显示顶部搜索栏
    #[serde(default = "default_true")]
    pub show_search: bool,
    /// 是否显示表情按钮与条目表情
    #[serde(default = "default_true")]
    pub show_emoji: bool,
    /// 是否显示条目标签行
    #[serde(default = "default_true")]
    pub show_tags: bool,
    /// 是否显示相对时间
    #[serde(default = "default_true")]
    pub show_time: bool,
    /// 是否显示类型徽章
    #[serde(default = "default_true")]
    pub show_type: bool,
    /// 是否在列表中显示图片缩略图
    #[serde(default = "default_true")]
    pub show_thumbnail: bool,
    /// 标签字号档位：0 小 / 1 中 / 2 大
    #[serde(default = "default_tag_size")]
    pub tag_size: i32,
    /// 数字键 1–9 快速粘贴对应条目
    #[serde(default)]
    pub number_paste: bool,
    /// 接管 Win+V 全局热键，呼出本应用（覆盖系统剪贴板历史）
    #[serde(default)]
    pub takeover_win_v: bool,
    /// 列表可滚动时显示回顶部按钮
    #[serde(default = "default_true")]
    pub show_scroll_top_button: bool,
    /// 标签管理器面板入口可见
    #[serde(default = "default_true")]
    pub tag_manager_enabled: bool,
    /// 窗口/卡片外边框可见
    #[serde(default = "default_true")]
    pub show_app_border: bool,
    /// 卡片显示来源应用图标
    #[serde(default = "default_true")]
    pub show_source_app_icon: bool,
    /// 仅当前选中条目常显操作按钮（未选中隐藏）
    #[serde(default)]
    pub hide_unselected_actions: bool,
    /// 钉住面板：复制/粘贴后保持主窗口驻留，不自动收起（false 时复制/粘贴后收起主窗口）
    #[serde(default)]
    pub keep_panel_open: bool,
    /// 自定义背景图不透明度 0.0–1.0
    #[serde(default = "default_bg_image_opacity")]
    pub background_image_opacity: f64,

    /// R3 骨架：多端同步总开关（暂未启用，预留 WebDAV / LAN / MQTT 选型）
    #[serde(default)]
    pub sync_enabled: bool,
    /// R3 骨架：同步后端标识（none / webdav / lan / mqtt）
    #[serde(default = "default_none")]
    pub sync_provider: String,
    /// R3 骨架：AI 助手总开关（暂未启用，预留本地 / 云端模型选型）
    #[serde(default)]
    pub ai_enabled: bool,
    /// R3 骨架：AI 提供方标识（none / ollama / openai-compatible）
    #[serde(default = "default_none")]
    pub ai_provider: String,
    /// OpenAI 兼容接口根地址（如 https://api.openai.com/v1）
    #[serde(default)]
    pub ai_base_url: String,
    /// API 密钥（本地明文存储，后续纳入落库加密）
    #[serde(default)]
    pub ai_api_key: String,
    /// 模型标识（如 gpt-4o-mini）
    #[serde(default)]
    pub ai_model: String,
    /// AI 多档案列表（旧单组 ai_* 字段保留作迁移回退）
    #[serde(default)]
    pub ai_profiles: Vec<AiProfile>,
    /// 当前活动档案 id（空表示回退到旧单组）
    #[serde(default)]
    pub ai_active_profile: String,
    /// R3 骨架：条目落库加密开关（暂未启用，预留 AES-GCM 对称加密）
    #[serde(default)]
    pub encrypt_enabled: bool,
    /// 凭据加密是否启用（C 档：仅加密本地凭据，条目内容不加密）
    #[serde(default)]
    pub enc_enabled: bool,
    /// 口令派生用随机 salt（base64）
    #[serde(default)]
    pub enc_salt: String,
    /// 口令校验密文（base64 nonce+ciphertext，加密固定校验串）
    #[serde(default)]
    pub enc_verifier: String,

    // ── ④档骨架（高风险后置：仅预留字段与选型注释，暂不落地实质实现）──
    // E2E 云同步方向：条目经端到端加密后再上云，云端/服务端仅见密文；
    // 密钥由本机口令/设备密钥派生，公钥加密会话密钥，私钥永不离机。
    /// E2E 端到端加密云同步开关（预留）
    #[serde(default)]
    pub e2e_enabled: bool,
    /// 本机公钥（base64，预留；用于对端公钥加密会话密钥）
    #[serde(default)]
    pub e2e_public_key: String,
    // 离线识图方向：本地 OCR / 图像识别模型，全程不联网；模型文件随包或首次启动按需下载。
    /// 离线识图模型开关（预留）
    #[serde(default)]
    pub offline_vision_enabled: bool,
    /// 离线识图模型标识（预留：本地模型路径或模型名）
    #[serde(default)]
    pub offline_vision_model: String,

    /// WebDAV 根地址（如 https://dav.example.com/remote.php/dav/files/name）
    #[serde(default)]
    pub sync_webdav_url: String,
    /// WebDAV 用户名
    #[serde(default)]
    pub sync_username: String,
    /// WebDAV 密码（本地明文存储，后续纳入落库加密）
    #[serde(default)]
    pub sync_password: String,
    /// 远端目录名（相对根地址，默认 phraseperch）
    #[serde(default = "default_sync_dir")]
    pub sync_dir: String,
    /// 是否开启自动同步
    #[serde(default)]
    pub sync_auto: bool,
    /// 自动同步间隔（分钟）：每个周期拉取远端增量并入本地
    #[serde(default = "default_sync_interval")]
    pub sync_interval_min: i64,
    /// 全量快照上传间隔（分钟）：距上次全量上传超过该间隔才把本地完整记录覆盖上传
    #[serde(default = "default_snapshot_interval")]
    pub sync_snapshot_interval_min: i64,
    /// 上次成功并入远端的 Unix 毫秒时间戳
    #[serde(default)]
    pub sync_last_at: i64,
    /// 上次全量快照上传的 Unix 毫秒时间戳
    #[serde(default)]
    pub sync_last_push_at: i64,

    /// 本机设备唯一标识（首次启动生成 uuid v4 并持久化），用于 MQTT client_id 与消息归属
    #[serde(default)]
    pub device_id: String,
    /// 本机设备名称（计算机名，启动时取 hostname 并持久化）
    #[serde(default)]
    pub device_name: String,
    /// MQTT 跨端通知总开关
    #[serde(default)]
    pub mqtt_enabled: bool,
    /// MQTT 协议：mqtt / mqtts / wss
    #[serde(default = "default_mqtt_protocol")]
    pub mqtt_protocol: String,
    /// MQTT 服务器主机名
    #[serde(default = "default_mqtt_server")]
    pub mqtt_server: String,
    /// MQTT 端口（1883 / 8883 / 443）
    #[serde(default = "default_mqtt_port")]
    pub mqtt_port: i32,
    /// MQTT 用户名（可选，空表示匿名）
    #[serde(default)]
    pub mqtt_username: String,
    /// MQTT 密码（可选）
    #[serde(default)]
    pub mqtt_password: String,
    /// 订阅/发布主题（空时首次启动按 device_id 生成默认主题）
    #[serde(default)]
    pub mqtt_topic: String,
    /// 收到远程变更/条目时是否弹出系统通知
    #[serde(default = "default_true")]
    pub mqtt_notify: bool,

    /// 局域网互传服务总开关
    #[serde(default)]
    pub lan_enabled: bool,
    /// 局域网服务监听端口
    #[serde(default = "default_lan_port")]
    pub lan_port: i32,
    /// 接收文件保存目录（空 = 数据目录/transfers）
    #[serde(default)]
    pub lan_save_dir: String,
    /// 空闲一段时间无设备连接后自动关闭服务
    #[serde(default = "default_true")]
    pub lan_auto_close: bool,
    /// 收到其他设备并入条目时是否弹出系统通知
    #[serde(default = "default_true")]
    pub lan_notify: bool,
    /// 主动推送目标设备地址（host:port，预留；文件/文件夹推送链路后续接线）
    #[serde(default)]
    pub lan_target: String,
}

fn default_true() -> bool {
    true
}
fn default_mqtt_protocol() -> String {
    "mqtts".to_string()
}
fn default_mqtt_server() -> String {
    "broker-cn.emqx.io".to_string()
}
fn default_mqtt_port() -> i32 {
    8883
}
fn default_lan_port() -> i32 {
    12345
}
fn default_mask_prefix() -> i32 {
    3
}
fn default_mask_suffix() -> i32 {
    4
}
fn default_click_paste_mode() -> String {
    "left_rich".to_string()
}
fn default_paste_method() -> String {
    "auto".to_string()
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
fn default_light_idle() -> i64 {
    15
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

fn default_update_channel() -> String {
    "stable".to_string()
}
fn default_none() -> String {
    "none".to_string()
}
fn default_quick_paste() -> String {
    "alt".to_string()
}
fn default_bg_opacity() -> f64 {
    0.72
}
fn default_bg_image_opacity() -> f64 {
    0.5
}
fn default_font_size() -> i32 {
    1
}

fn default_tag_size() -> i32 {
    1
}

fn default_sync_dir() -> String {
    "phraseperch".to_string()
}

fn default_sync_interval() -> i64 {
    120
}

fn default_snapshot_interval() -> i64 {
    720
}
fn default_sound_volume() -> f64 {
    0.12
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            hotkey: default_hotkey(),
            sequential_hotkey: default_sequential_hotkey(),
            plain_paste_hotkey: default_plain_hotkey(),
            search_hotkey: default_search_hotkey(),
            copy_only_hotkey: String::new(),
            deduplicate: true,
            persistent: true,
            persistent_limit_enabled: false,
            persistent_limit: default_limit(),
            light_mode_enabled: false,
            light_mode_idle_minutes: default_light_idle(),
            capture_files: true,
            capture_rich_text: true,
            privacy_protection: true,
            mask_phone: true,
            mask_email: true,
            mask_id_card: true,
            mask_url: false,
            mask_secret: false,
            mask_password: false,
            mask_prefix_visible: default_mask_prefix(),
            mask_suffix_visible: default_mask_suffix(),
            mask_email_domain: true,
            click_paste_mode: default_click_paste_mode(),
            paste_method: default_paste_method(),
            custom_mask_patterns: Vec::new(),
            show_rich_preview: true,
            theme: default_theme(),
            color_mode: default_color_mode(),
            accent_palette: String::new(),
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
            app_cleanup_policies: Vec::new(),
            tag_colors: std::collections::HashMap::new(),
            sound_feedback: true,
            sound_paste: true,
            sound_volume: default_sound_volume(),
            compact_mode: false,
            font_size: default_font_size(),
            split_view: true,
            click_copy_only: false,
            arrow_key_selection: true,
            follow_mouse: false,
            sequential_mode: false,
            notify_enabled: true,
            update_channel: default_update_channel(),
            auto_update_check: false,
            custom_background: String::new(),
            cleanup_days: 0,
            app_overrides: std::collections::HashMap::new(),
            show_search: true,
            show_emoji: true,
            show_tags: true,
            show_time: true,
            show_type: true,
            show_thumbnail: true,
            tag_size: 1,
            number_paste: false,
            takeover_win_v: false,
            show_scroll_top_button: true,
            tag_manager_enabled: true,
            show_app_border: true,
            show_source_app_icon: true,
            hide_unselected_actions: false,
            keep_panel_open: false,
            background_image_opacity: default_bg_image_opacity(),
            sync_enabled: false,
            sync_provider: default_none(),
            ai_enabled: false,
            ai_provider: default_none(),
            ai_base_url: String::new(),
            ai_api_key: String::new(),
            ai_model: String::new(),
            ai_profiles: Vec::new(),
            ai_active_profile: String::new(),
            encrypt_enabled: false,
            enc_enabled: false,
            enc_salt: String::new(),
            enc_verifier: String::new(),
            e2e_enabled: false,
            e2e_public_key: String::new(),
            offline_vision_enabled: false,
            offline_vision_model: String::new(),
            sync_webdav_url: String::new(),
            sync_username: String::new(),
            sync_password: String::new(),
            sync_dir: default_sync_dir(),
            sync_auto: false,
            sync_interval_min: default_sync_interval(),
            sync_snapshot_interval_min: default_snapshot_interval(),
            sync_last_at: 0,
            sync_last_push_at: 0,
            device_id: String::new(),
            device_name: String::new(),
            mqtt_enabled: false,
            mqtt_protocol: default_mqtt_protocol(),
            mqtt_server: default_mqtt_server(),
            mqtt_port: default_mqtt_port(),
            mqtt_username: String::new(),
            mqtt_password: String::new(),
            mqtt_topic: String::new(),
            mqtt_notify: default_true(),
            lan_enabled: false,
            lan_port: default_lan_port(),
            lan_save_dir: String::new(),
            lan_auto_close: default_true(),
            lan_notify: default_true(),
            lan_target: String::new(),
        }
    }
}
