import { invoke } from "@tauri-apps/api/core";
import type { ClipboardEntry, Settings, UpdateStatus, ImportResult, BackupResult, StickerInfo, EncStatus, LanStatus, LanMessage, DeviceInfo, LanPeer, AutostartStatus, ClipboardHistoryStatus, ThemePack, TextFilePreview, StatsOverview } from "./types";

export interface ListParams {
  [key: string]: unknown;
  search?: string;
  type_filter?: string;
  tag?: string;
  favorites_only?: boolean;
  source_app?: string;
  start_ts?: number;
  end_ts?: number;
  sort_desc?: boolean;
  limit?: number;
  offset?: number;
}

export const api = {
  listEntries(params: ListParams = {}): Promise<ClipboardEntry[]> {
    return invoke("list_entries", params);
  },
  getEntry(id: number): Promise<ClipboardEntry> {
    return invoke("get_entry", { id });
  },
  entryOcrText(id: number): Promise<string> {
    return invoke("entry_ocr_text", { id });
  },
  /** 条目的自动过期时间（毫秒时间戳）；未登记返回 null。 */
  entryTtl(id: number): Promise<number | null> {
    return invoke("entry_ttl", { id });
  },
  /** 洞察面板聚合数据；`tzOffsetMin` 传 `new Date().getTimezoneOffset()`。 */
  statsOverview(tzOffsetMin: number): Promise<StatsOverview> {
    return invoke("stats_overview", { tzOffsetMin });
  },
  deleteEntry(id: number): Promise<void> {
    return invoke("delete_entry", { id });
  },
  deleteEntries(ids: number[]): Promise<number> {
    return invoke("delete_entries", { ids });
  },
  clearHistory(keepPinned = true): Promise<void> {
    return invoke("clear_history", { keepPinned });
  },
  mergeDuplicates(): Promise<[number, number]> {
    return invoke("merge_duplicates");
  },
  togglePin(id: number): Promise<boolean> {
    return invoke("toggle_pin", { id });
  },
  toggleFavorite(id: number): Promise<boolean> {
    return invoke("toggle_favorite", { id });
  },
  updatePinnedOrder(orders: [number, number][]): Promise<void> {
    return invoke("update_pinned_order", { orders });
  },
  updateTags(id: number, tags: string[]): Promise<void> {
    return invoke("update_tags", { id, tags });
  },
  renameTag(oldTag: string, newTag: string): Promise<void> {
    return invoke("rename_tag", { old: oldTag, new: newTag });
  },
  updateContent(id: number, content: string): Promise<void> {
    return invoke("update_content", { id, content });
  },
  addManualEntry(text: string): Promise<void> {
    return invoke("add_manual_entry", { text });
  },
  saveEntriesBatch(ids: number[], dir: string): Promise<number> {
    return invoke("save_entries_batch", { ids, dir });
  },
  revealFile(id: number): Promise<void> {
    return invoke("reveal_file", { id });
  },
  updateNote(id: number, note: string): Promise<void> {
    return invoke("update_note", { id, note });
  },
  listTags(): Promise<string[]> {
    return invoke("list_tags");
  },
  addTag(name: string): Promise<void> {
    return invoke("add_tag", { name });
  },
  removeTag(tag: string): Promise<void> {
    return invoke("remove_tag", { tag });
  },
  getSettings(): Promise<Settings> {
    return invoke("get_settings");
  },
  saveSettings(settings: Settings): Promise<void> {
    return invoke("save_settings", { settings });
  },
  exportSettings(): Promise<string> {
    return invoke("export_settings");
  },
  exportSettingsToFile(path: string): Promise<void> {
    return invoke("export_settings_to_file", { path });
  },
  importSettings(payload: string): Promise<Settings> {
    return invoke("import_settings", { payload });
  },
  importSettingsFromFile(path: string): Promise<Settings> {
    return invoke("import_settings_from_file", { path });
  },
  copyToClipboard(id: number, plain = false): Promise<void> {
    return invoke("copy_to_clipboard", { id, plain });
  },
  pasteEntry(id: number, plain = false): Promise<void> {
    return invoke("paste_entry", { id, plain });
  },
  copyText(text: string): Promise<void> {
    return invoke("copy_text", { text });
  },
  /// 后端系统蜂鸣兜底：WebAudio 不可用 / 挂起时由 Rust 走 MessageBeep。
  playBeep(): Promise<void> {
    return invoke("play_beep");
  },
  hideMainWindow(): Promise<void> {
    return invoke("hide_main_window");
  },
  setWindowPinned(pinned: boolean): Promise<void> {
    return invoke("set_window_pinned", { pinned });
  },
  getWindowPinned(): Promise<boolean> {
    return invoke("get_window_pinned");
  },
  queueList(): Promise<ClipboardEntry[]> {
    return invoke("queue_list");
  },
  queueAdd(id: number): Promise<number> {
    return invoke("queue_add", { id });
  },
  queueRemove(id: number): Promise<number> {
    return invoke("queue_remove", { id });
  },
  queueClear(): Promise<void> {
    return invoke("queue_clear");
  },
  queuePasteNext(plain = false): Promise<ClipboardEntry | null> {
    return invoke("queue_paste_next", { plain });
  },
  openExternal(id: number): Promise<void> {
    return invoke("open_external", { id });
  },
  setBackground(source: string | null): Promise<string> {
    return invoke("set_background", { source });
  },
  getUpdateStatus(): Promise<UpdateStatus> {
    return invoke("get_update_status");
  },
  downloadAndInstall(): Promise<void> {
    return invoke("download_and_install");
  },
  importHistoryDb(path: string): Promise<ImportResult> {
    return invoke("import_history_db", { path });
  },
  readTextFilePreview(path: string): Promise<TextFilePreview> {
    return invoke("read_text_file_preview", { path });
  },
  openDataFolder(): Promise<void> {
    return invoke("open_data_folder");
  },
  resetSettings(): Promise<Settings> {
    return invoke("reset_settings");
  },
  cleanupImageCache(): Promise<number> {
    return invoke("cleanup_image_cache");
  },
  exportBackupToFile(path: string): Promise<void> {
    return invoke("export_backup_to_file", { path });
  },
  importBackupFromFile(path: string): Promise<BackupResult> {
    return invoke("import_backup_from_file", { path });
  },
  /** 选中条目导出：format 取 md / txt / csv，返回导出条数。 */
  exportEntriesToFile(ids: number[], format: string, path: string): Promise<number> {
    return invoke("export_entries_to_file", { ids, format, path });
  },
  /** 立即写一份自动备份，返回文件名。 */
  autoBackupRun(): Promise<string> {
    return invoke("auto_backup_run");
  },
  /** 打开自动备份目录。 */
  autoBackupOpenDir(): Promise<void> {
    return invoke("auto_backup_open_dir");
  },
  /** 唤出 / 收起迷你快捷粘贴窗。 */
  quickShow(): Promise<void> {
    return invoke("quick_show");
  },
  quickHide(): Promise<void> {
    return invoke("quick_hide");
  },
  saveEntryImage(id: number, target: string): Promise<void> {
    return invoke("save_entry_image", { id, target });
  },
  openSticker(id: number): Promise<void> {
    return invoke("open_sticker", { id });
  },
  closeSticker(label: string): Promise<void> {
    return invoke("close_sticker", { label });
  },
  saveStickerGeometry(id: number, x: number, y: number, width: number, height: number): Promise<void> {
    return invoke("save_sticker_geometry", { id, x, y, width, height });
  },
  saveStickerImage(id: number, target: string): Promise<void> {
    return invoke("save_sticker_image", { id, target });
  },
  listStickers(): Promise<StickerInfo[]> {
    return invoke("list_stickers");
  },
  focusSticker(label: string): Promise<void> {
    return invoke("focus_sticker", { label });
  },
  toggleStickerPin(label: string): Promise<boolean> {
    return invoke("toggle_sticker_pin", { label });
  },
  closeAllStickers(): Promise<void> {
    return invoke("close_all_stickers");
  },
  encryptionStatus(): Promise<EncStatus> {
    return invoke("encryption_status");
  },
  setupEncryption(password: string): Promise<void> {
    return invoke("setup_encryption", { password });
  },
  unlock(password: string): Promise<boolean> {
    return invoke("unlock", { password });
  },
  lock(): Promise<void> {
    return invoke("lock");
  },
  changeEncryptionPassword(oldPassword: string, newPassword: string): Promise<void> {
    return invoke("change_encryption_password", { oldPassword, newPassword });
  },
  resetEncryption(): Promise<void> {
    return invoke("reset_encryption");
  },
  lanStatus(): Promise<LanStatus> {
    return invoke("lan_status");
  },
  lanStart(): Promise<number> {
    return invoke("lan_start_command");
  },
  lanStop(): Promise<void> {
    return invoke("lan_stop_command");
  },
  lanMessages(): Promise<LanMessage[]> {
    return invoke("lan_messages");
  },

  lanClearHistory(): Promise<number> {
    return invoke("lan_clear_history");
  },
  lanOpenFolder(): Promise<void> {
    return invoke("lan_open_folder");
  },
  lanSendText(content: string): Promise<LanMessage> {
    return invoke("lan_send_text", { content });
  },
  lanDevices(): Promise<DeviceInfo[]> {
    return invoke("lan_devices");
  },
  lanPeers(): Promise<LanPeer[]> {
    return invoke("lan_peers");
  },
  lanPairOpen(seconds?: number): Promise<number> {
    return invoke("lan_pair_open", { seconds: seconds ?? 120 });
  },
  lanPairApply(target: string): Promise<LanPeer> {
    return invoke("lan_pair_apply", { target });
  },
  lanLocalAddrs(): Promise<string[]> {
    return invoke("lan_local_addrs");
  },
  lanSendFile(entryId: number): Promise<LanMessage> {
    return invoke("lan_send_file", { entry_id: entryId });
  },
  lanPullFile(entryId: number): Promise<ClipboardEntry> {
    return invoke("lan_pull_file", { entry_id: entryId });
  },
  adminStatus(): Promise<AutostartStatus> {
    return invoke("admin_status");
  },
  restartAsAdmin(): Promise<void> {
    return invoke("restart_as_admin_command");
  },
  elevatedAutostartSet(install: boolean): Promise<void> {
    return invoke("elevated_autostart_set", { install });
  },
  clipboardHistory(): Promise<ClipboardHistoryStatus> {
    return invoke("clipboard_history_command");
  },
  setClipboardHistory(enabled: boolean): Promise<void> {
    return invoke("set_clipboard_history_command", { enabled });
  },
  restartExplorer(): Promise<void> {
    return invoke("restart_explorer_command");
  },
  listThemes(): Promise<ThemePack[]> {
    return invoke("list_themes");
  },
  installTheme(srcPath: string): Promise<ThemePack> {
    return invoke("install_theme", { src_path: srcPath });
  },
  uninstallTheme(id: string): Promise<void> {
    return invoke("uninstall_theme", { id });
  },
  getInstalledThemeCss(themeId: string): Promise<string> {
    return invoke("get_installed_theme_css", { themeId });
  },
  getVideoThumbnail(path: string): Promise<string> {
    return invoke("get_video_thumbnail", { path });
  },
  startNativeDrag(request: NativeDragRequest): Promise<void> {
    return invoke("start_native_drag", { request });
  },
  openExternalUrl(url: string): Promise<void> {
    return invoke("open_external_url", { url });
  },
};

export interface NativeDragRequest {
  files: string[];
  text: string | null;
  html: string | null;
  url: string | null;
  preview: string;
  previewWidth: number;
  previewHeight: number;
  grabX: number;
  grabY: number;
  scale: number;
}
