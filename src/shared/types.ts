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
  tags: string[];
  note: string;
  use_count: number;
}

export interface Settings {
  hotkey: string;
  sequential_hotkey: string;
  plain_paste_hotkey: string;
  search_hotkey: string;
  deduplicate: boolean;
  persistent_limit_enabled: boolean;
  persistent_limit: number;
  capture_files: boolean;
  capture_rich_text: boolean;
  privacy_protection: boolean;
  theme: string;
  color_mode: string;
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
  tag_colors: Record<string, string>;
  sound_feedback: boolean;
  compact_mode: boolean;
  font_size: number;
  split_view: boolean;
  click_copy_only: boolean;
  custom_background: string;
  cleanup_days: number;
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
