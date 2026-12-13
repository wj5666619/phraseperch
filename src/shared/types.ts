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
  custom_background: string;
  cleanup_days: number;
  app_overrides: Record<string, string>;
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
  // R3 骨架（预留，暂未启用）
  sync_enabled: boolean;
  sync_provider: string;
  encrypt_enabled: boolean;
  enc_enabled: boolean;
  enc_salt: string;
  enc_verifier: string;
  e2e_enabled: boolean;
  e2e_public_key: string;
  sync_webdav_url: string;
  sync_username: string;
  sync_password: string;
  sync_dir: string;
  sync_auto: boolean;
  sync_interval_min: number;
  sync_snapshot_interval_min: number;
  sync_last_at: number;
  sync_last_push_at: number;
  device_id: string;
  device_name: string;
  mqtt_enabled: boolean;
  mqtt_protocol: string;
  mqtt_server: string;
  mqtt_port: number;
  mqtt_username: string;
  mqtt_password: string;
  mqtt_topic: string;
  mqtt_notify: boolean;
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
}

export interface UpdateStatus {
  currentVersion: string;
  channel: string;
  autoCheck: boolean;
  configured: boolean;
  available: boolean;
  latestVersion: string;
  note: string;
}

export interface SyncReport {
  uploaded: number;
  imported: number;
  skipped: number;
  images: number;
  lastAt: number;
  message: string;
}

export interface EncStatus {
  enabled: boolean;
  unlocked: boolean;
}

export interface MqttStatus {
  connected: boolean;
  enabled: boolean;
}

export interface LanStatus {
  enabled: boolean;
  port: number;
  ip: string;
  online: number;
  saveDir: string;
  token: string;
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

export interface InstalledApp {
  name: string;
  path: string;
}

export interface AutostartStatus {
  isAdmin: boolean;
  hkcu: boolean;
  hklm: boolean;
}

export interface ClipboardHistoryStatus {
  historyEnabled: boolean;
  cloudEnabled: boolean;
}

export interface ThemePack {
  id: string;
  name: string;
  skin: string;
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
