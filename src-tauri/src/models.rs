use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

/// 当前 Unix 毫秒时间戳（标准库实现，避免引入 chrono）。
pub fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// 随行同步的文件本体远端引用（file/video）：内容指纹 + 原始文件名，
/// 供跨端并入后按 WebDAV `files/<hash>/<name>` 回补落盘；瞬态字段，不落库。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct FileRef {
    #[serde(default)]
    pub name: String,
    /// 内容 SHA-256 前 16 位 hex（远端目录名，去重寻址）
    #[serde(default)]
    pub hash: String,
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
    /// 随行同步的文件本体远端引用（file/video；回补寻址用，瞬态不落库）
    #[serde(default)]
    pub file_refs: Vec<FileRef>,
    /// 图片 OCR 出的文字（明文索引，供搜索命中；开启条目加密时为空，不进密文库）
    #[serde(default)]
    pub ocr_text: String,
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

/// 窗口几何（逻辑坐标，随设置持久化）
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WindowGeometry {
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(default)]
    pub w: f64,
    #[serde(default)]
    pub h: f64,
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
    /// 独立标签名表（可在未选中条目时新建；条目挂载时去重合并）
    #[serde(default)]
    pub tag_names: Vec<String>,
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
    /// 检测到新版本后后台自动下载更新包（安装仍需用户确认）
    #[serde(default = "default_true")]
    pub auto_download_update: bool,
    /// 自定义背景图文件绝对路径（空 = 无背景图）
    #[serde(default)]
    pub custom_background: String,
    /// 历史保留天数（0 = 不过期；非置顶条目超期清理）
    #[serde(default)]
    pub cleanup_days: i64,
    /// 图片文字识别：把截图/图片里的文字认出来写进索引，图片也能被关键词搜到。
    /// 条目加密开启时自动跳过（避免图片里的敏感文字以明文落库）。
    #[serde(default = "default_true")]
    pub ocr_enabled: bool,

    /// 列表/外观显示开关：是否显示顶部搜索栏
    #[serde(default = "default_true")]
    pub show_search: bool,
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

    /// 窗口持久化几何（逻辑坐标）：用户手动调整宽高位置后记忆，重启/呼出还原
    #[serde(default)]
    pub window_geometry: Option<WindowGeometry>,

    /// 是否在主窗口展示公告推送；关闭后不拉取、不展示
    #[serde(default = "default_true")]
    pub announcements_enabled: bool,
    /// 已读公告 id 列表：关闭后不再在主窗口底部轮播
    #[serde(default)]
    pub dismissed_announcements: Vec<String>,

    /// 本机设备唯一标识（首次启动生成 uuid v4 并持久化），用于消息归属
    #[serde(default)]
    pub device_id: String,
    /// 本机设备名称（计算机名，启动时取 hostname 并持久化）
    #[serde(default)]
    pub device_name: String,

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
    /// 本机局域网配对令牌（入站写请求校验；首次启动自动生成并落盘）
    #[serde(default)]
    pub lan_token: String,
    /// 出站目标设备配对令牌（随请求头发送到对端校验）
    #[serde(default)]
    pub lan_target_token: String,
    /// 收到文本条目后自动复制到本机剪贴板
    #[serde(default)]
    pub lan_auto_copy: bool,
    /// 收到文件后用默认程序自动打开
    #[serde(default)]
    pub lan_auto_open: bool,
    /// 「允许同网段设备自助配对」窗口的截止时间（毫秒时间戳，0 = 未开启）。
    /// 只有在这个窗口内，/pair 才会把本机令牌交给请求方，窗口一过立即失效。
    #[serde(default)]
    pub lan_pair_until: i64,

    /// 敏感条目自动过期：命中脱敏规则的内容在 N 小时后自动删除
    #[serde(default)]
    pub ttl_enabled: bool,
    /// 自动过期时长（小时，1–720）
    #[serde(default = "default_ttl_hours")]
    pub ttl_hours: i64,

    /// 自动备份：按间隔把条目与图片原图导出到备份目录
    #[serde(default = "default_true")]
    pub auto_backup_enabled: bool,
    /// 自动备份间隔（小时，1–720）
    #[serde(default = "default_backup_interval")]
    pub auto_backup_interval_hours: i64,
    /// 自动备份保留份数（1–60，超出删最旧）
    #[serde(default = "default_backup_keep")]
    pub auto_backup_keep: i64,
    /// 自动备份目录（空 = 数据目录/backups）
    #[serde(default)]
    pub auto_backup_dir: String,
    /// 上次自动备份完成时间（毫秒时间戳，0 = 从未备份）
    #[serde(default)]
    pub auto_backup_last_at: i64,

    /// 迷你快捷粘贴窗热键（空 = 未绑定）
    #[serde(default = "default_quick_hotkey")]
    pub quick_hotkey: String,
}

fn default_true() -> bool {
    true
}
fn default_lan_port() -> i32 {
    12345
}
fn default_ttl_hours() -> i64 {
    24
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
fn default_quick_hotkey() -> String {
    "Alt+Shift+Space".to_string()
}
fn default_backup_interval() -> i64 {
    24
}
fn default_backup_keep() -> i64 {
    5
}
fn default_limit() -> i64 {
    500
}
fn default_light_idle() -> i64 {
    15
}
fn default_theme() -> String {
    "sticky".to_string()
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
            tag_names: Vec::new(),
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
            auto_download_update: default_true(),
            custom_background: String::new(),
            cleanup_days: 0,
            ocr_enabled: true,
            show_search: true,
            show_tags: true,
            show_time: true,
            show_type: true,
            show_thumbnail: true,
            tag_size: default_tag_size(),
            number_paste: false,
            takeover_win_v: false,
            show_scroll_top_button: true,
            tag_manager_enabled: true,
            show_app_border: true,
            show_source_app_icon: true,
            hide_unselected_actions: false,
            keep_panel_open: false,
            background_image_opacity: default_bg_image_opacity(),
            encrypt_enabled: false,
            enc_enabled: false,
            enc_salt: String::new(),
            enc_verifier: String::new(),
            announcements_enabled: default_true(),
            window_geometry: None,
            dismissed_announcements: Vec::new(),
            device_id: String::new(),
            device_name: String::new(),
            lan_enabled: false,
            lan_port: default_lan_port(),
            lan_save_dir: String::new(),
            lan_auto_close: default_true(),
            lan_notify: default_true(),
            lan_target: String::new(),
            lan_token: String::new(),
            lan_target_token: String::new(),
            lan_auto_copy: false,
            lan_auto_open: false,
            lan_pair_until: 0,
            ttl_enabled: false,
            ttl_hours: default_ttl_hours(),
            auto_backup_enabled: true,
            auto_backup_interval_hours: default_backup_interval(),
            auto_backup_keep: default_backup_keep(),
            auto_backup_dir: String::new(),
            auto_backup_last_at: 0,
            quick_hotkey: default_quick_hotkey(),
        }
    }
}

impl Settings {
    /// 把外部传入 / 落盘读到的配置规范化：数值钳制到合法区间，枚举字段兜底默认值，
    /// 避免损坏配置、导入异常值或绕过前端导致越界。
    pub fn normalize(&mut self) {
        self.sound_volume = self.sound_volume.clamp(0.0, 1.0);
        self.background_opacity = self.background_opacity.clamp(0.30, 1.00);
        self.background_image_opacity = self
            .background_image_opacity
            .clamp(0.0, 1.0);
        self.mask_prefix_visible = self.mask_prefix_visible.clamp(0, 20);
        self.mask_suffix_visible = self.mask_suffix_visible.clamp(0, 20);
        self.cleanup_days = self.cleanup_days.max(0);
        self.persistent_limit = self.persistent_limit.clamp(1, 10_000);
        self.light_mode_idle_minutes = self.light_mode_idle_minutes.clamp(1, 1440);
        self.lan_port = self.lan_port.clamp(1, 65535);
        self.lan_pair_until = self.lan_pair_until.max(0);
        self.ttl_hours = self.ttl_hours.clamp(1, 720);
        self.font_size = match self.font_size {
            0 | 1 | 2 => self.font_size,
            _ => 1,
        };
        self.tag_size = match self.tag_size {
            0 | 1 | 2 => self.tag_size,
            _ => 1,
        };
        self.click_paste_mode = match self.click_paste_mode.as_str() {
            "left_rich" | "left_plain" => self.click_paste_mode.clone(),
            _ => "left_rich".to_string(),
        };
        self.paste_method = match self.paste_method.as_str() {
            "auto" | "ctrl_v" | "shift_insert" | "game_mode" => self.paste_method.clone(),
            _ => "auto".to_string(),
        };
        self.quick_paste_modifier = match self.quick_paste_modifier.as_str() {
            "disabled" | "ctrl" | "alt" | "shift" | "meta" => self.quick_paste_modifier.clone(),
            _ => "alt".to_string(),
        };
        self.color_mode = match self.color_mode.as_str() {
            "auto" | "light" | "dark" => self.color_mode.clone(),
            _ => "auto".to_string(),
        };
        self.language = match self.language.as_str() {
            "zh" | "en" => self.language.clone(),
            _ => "zh".to_string(),
        };
        self.update_channel = match self.update_channel.as_str() {
            "stable" | "beta" => self.update_channel.clone(),
            _ => "stable".to_string(),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_clamps_out_of_range_and_falls_back_enums() {
        let mut s = Settings::default();
        s.sound_volume = 5.0;
        s.background_opacity = 0.1;
        s.background_image_opacity = -0.5;
        s.cleanup_days = -3;
        s.persistent_limit = 99_999;
        s.light_mode_idle_minutes = 9999;
        s.lan_port = 99_999;
        s.font_size = 7;
        s.tag_size = 9;
        s.click_paste_mode = "bogus".to_string();
        s.paste_method = "bogus".to_string();
        s.quick_paste_modifier = "bogus".to_string();
        s.color_mode = "bogus".to_string();
        s.language = "bogus".to_string();
        s.update_channel = "bogus".to_string();

        s.normalize();

        assert_eq!(s.sound_volume, 1.0);
        assert_eq!(s.background_opacity, 0.30);
        assert_eq!(s.background_image_opacity, 0.0);
        assert_eq!(s.cleanup_days, 0);
        assert_eq!(s.persistent_limit, 10_000);
        assert_eq!(s.light_mode_idle_minutes, 1440);
        assert_eq!(s.lan_port, 65535);
        assert_eq!(s.font_size, 1);
        assert_eq!(s.tag_size, 1);
        assert_eq!(s.click_paste_mode, "left_rich");
        assert_eq!(s.paste_method, "auto");
        assert_eq!(s.quick_paste_modifier, "alt");
        assert_eq!(s.color_mode, "auto");
        assert_eq!(s.language, "zh");
        assert_eq!(s.update_channel, "stable");
    }
}
