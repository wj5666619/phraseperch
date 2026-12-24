export interface ClipboardEntry {
  id: number;
  content_type: string;
  content: string;
  html_content?: string | null;
  source_app: string;
  source_app_path?: string | null;
  thumbnail?: string | null;
  timestamp: number;
  created_at: number;
  last_used_at: number;
  sort_at: number;
  preview: string;
  is_pinned: boolean;
  is_favorite: boolean;
  is_external?: boolean;
  pinned_order?: number;
  file_preview_exists?: boolean;
  app_icon?: string | null;
  file_icon?: string | null;
  tags: string[];
  note: string;
  use_count: number;
  device_id?: string;
  device_name?: string;
  fileRefs?: FileRef[];
  /** 图片 OCR 出的文字（明文索引；列表搜索与命中高亮都会用到） */
  ocr_text?: string;
}

export interface FileRef {
  name: string;
  hash: string;
}

export interface AppCleanupPolicy {
  id: string;
  enabled: boolean;
  appName: string;
  appPath: string;
  action: "ignore" | "clean";
  contentTypes: string[];
  cleanupRules: string[];
}

export interface Settings {
  hotkey: string;
  sequential_hotkey: string;
  plain_paste_hotkey: string;
  search_hotkey: string;
  copy_only_hotkey: string;
  deduplicate: boolean;
  persistent: boolean;
  persistent_limit_enabled: boolean;
  persistent_limit: number;
  light_mode_enabled: boolean;
  light_mode_idle_minutes: number;
  capture_files: boolean;
  capture_rich_text: boolean;
  privacy_protection: boolean;
  mask_phone: boolean;
  mask_email: boolean;
  mask_id_card: boolean;
  mask_url: boolean;
  mask_secret: boolean;
  mask_password: boolean;
  mask_prefix_visible: number;
  mask_suffix_visible: number;
  mask_email_domain: boolean;
  click_paste_mode: string;
  paste_method: string;
  custom_mask_patterns: string[];
  show_rich_preview: boolean;
  theme: string;
  color_mode: string;
  accent_palette: string;
  language: string;
  quick_paste_modifier: string;
  delete_after_paste: boolean;
  move_to_top_after_paste: boolean;
  start_minimized: boolean;
  autostart: boolean;
  background_opacity: number;
  hide_tray_icon: boolean;
  edge_docking: boolean;
  ignore_apps: string[];
  app_cleanup_policies: AppCleanupPolicy[];
  tag_colors: Record<string, string>;
  tag_names: string[];
  sound_feedback: boolean;
  sound_paste: boolean;
  sound_volume: number;
  compact_mode: boolean;
  font_size: number;
  split_view: boolean;
  click_copy_only: boolean;
  arrow_key_selection: boolean;
  follow_mouse: boolean;
  sequential_mode: boolean;
  notify_enabled: boolean;
  update_channel: string;
  auto_update_check: boolean;
  auto_download_update: boolean;
  custom_background: string;
  cleanup_days: number;
  /** 图片文字识别：截图里的文字进搜索索引（条目加密开启时不生效） */
  ocr_enabled: boolean;
  show_search: boolean;
  show_tags: boolean;
  show_time: boolean;
  show_type: boolean;
  show_thumbnail: boolean;
  tag_size: number;
  number_paste: boolean;
  takeover_win_v: boolean;
  show_scroll_top_button: boolean;
  tag_manager_enabled: boolean;
  show_app_border: boolean;
  show_source_app_icon: boolean;
  hide_unselected_actions: boolean;
  keep_panel_open: boolean;
  background_image_opacity: number;
  encrypt_enabled: boolean;
  enc_enabled: boolean;
  enc_salt: string;
  enc_verifier: string;
  announcements_enabled: boolean;
  window_geometry?: { x: number; y: number; w: number; h: number } | null;
  dismissed_announcements: string[];
  device_id: string;
  device_name: string;
  lan_enabled: boolean;
  lan_port: number;
  lan_save_dir: string;
  lan_auto_close: boolean;
  lan_notify: boolean;
  lan_target: string;
  lan_token: string;
  lan_target_token: string;
  lan_auto_copy: boolean;
  lan_auto_open: boolean;
  lan_pair_until: number;
  /** 敏感条目自动过期：命中脱敏规则的内容到期自动删除 */
  ttl_enabled: boolean;
  /** 自动过期时长（小时，1–720） */
  ttl_hours: number;
  /** 自动备份开关 */
  auto_backup_enabled: boolean;
  /** 自动备份间隔（小时，1–720） */
  auto_backup_interval_hours: number;
  /** 自动备份保留份数（1–60） */
  auto_backup_keep: number;
  /** 自动备份目录（空 = 数据目录/backups） */
  auto_backup_dir: string;
  /** 上次自动备份时间（毫秒时间戳，0 = 从未） */
  auto_backup_last_at: number;
  /** 迷你快捷粘贴窗热键（空 = 未绑定） */
  quick_hotkey: string;
}

export interface UpdateStatus {
  currentVersion: string;
  channel: string;
  autoCheck: boolean;
  configured: boolean;
  /** 是否有新版本可用（兼容字段，优先看 status）。 */
  available: boolean;
  /** 三态：有更新 / 已是最新 / 检查失败。 */
  status: "available" | "up_to_date" | "failed";
  latestVersion: string;
  note: string;
}

export interface EncStatus {
  enabled: boolean;
  unlocked: boolean;
}

export interface LanStatus {
  enabled: boolean;
  port: number;
  ip: string;
  online: number;
  saveDir: string;
  token: string;
}

/** 同网段广播发现到的设备（不含令牌，令牌需在对方开启配对窗口后换取）。 */
export interface LanPeer {
  id: string;
  name: string;
  ip: string;
  port: number;
  version: string;
  host: string;
  address: string;
  lastSeen: number;
}

export interface LanMessage {
  id: number;
  direction: string;
  msgType: string;
  content: string;
  timestamp: number;
  senderId: string;
  senderName: string;
  filePath: string | null;
}

export interface DeviceInfo {
  id: string;
  name: string;
  lastSeen: number;
}

export interface AutostartStatus {
  isAdmin: boolean;
  hkcu: boolean;
  hklm: boolean;
  taskInstalled: boolean;
}

export interface ClipboardHistoryStatus {
  historyEnabled: boolean;
  cloudEnabled: boolean;
}

export interface ThemeLocalized {
  zh?: string | null;
  en?: string | null;
}

export interface ThemePack {
  id: string;
  packageId: string;
  name: ThemeLocalized;
  description: ThemeLocalized | null;
  category: string;
  version: string;
  supportsCustomBackground: boolean;
  supportsSurfaceOpacity: boolean;
  windowMaterial: string;
  /** 旧 JSON 包映射的内置皮肤；新 ZIP 包为空 */
  skin: string;
  /** 旧 JSON 包强调色；新 ZIP 包为空 */
  accent: string;
}

export interface ImportResult {
  source: string;
  total: number;
  imported: number;
  skipped: number;
  skippedEmpty: number;
  skippedDup: number;
  skippedFailed: number;
}

export interface BackupResult {
  total: number;
  imported: number;
  skipped: number;
  skippedDup: number;
  skippedFailed: number;
}

export interface TextFilePreview {
  name: string;
  content: string;
  truncated: boolean;
  size: number;
}

export interface StickerInfo {
  label: string;
  entryId: number;
  preview: string;
  alwaysOnTop: boolean;
}

export type ContentTypeFilter =
  | "text"
  | "link"
  | "image"
  | "file"
  | "code"
  | "video"
  | "rich_text"
  | "";

/** 统计里的一条「名称 → 计数」（类型分布 / 来源排行 / 每日新增共用）。 */
export interface CountItem {
  name: string;
  count: number;
}

/** 最常粘贴的条目摘要。 */
export interface TopEntry {
  id: number;
  preview: string;
  content_type: string;
  source_app: string;
  use_count: number;
  last_used_at: number;
}

/** 洞察面板的聚合数据，一次 IPC 取齐。 */
export interface StatsOverview {
  total: number;
  pinned: number;
  favorite: number;
  added_7d: number;
  added_30d: number;
  used_total: number;
  used_7d: number;
  oldest_ts: number | null;
  types: CountItem[];
  top_apps: CountItem[];
  top_entries: TopEntry[];
  /** `name` 是该本地日 0 点的毫秒时间戳字符串 */
  daily: CountItem[];
  /** 数据目录占用字节数 */
  storage_bytes: number;
}
