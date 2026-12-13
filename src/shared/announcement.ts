import { useEffect, useState, useCallback, useRef } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { api } from "./ipc";

export interface Announcement {
  id: string;
  type: "info" | "warning" | "update" | "promotion";
  title: string;
  message: string;
  textColor?: string;
  link?: string;
  linkText?: string;
  /** 仅对该版本展示 */
  versionTarget?: string;
  /** 仅对不低于该版本的客户端展示 */
  minVersion?: string;
  /** 仅对不高于该版本的客户端展示 */
  maxVersion?: string;
  /** 是否强制弹窗（预留，当前以底部 ticker 展示） */
  forceOpen?: boolean;
  createdAt?: string;
}

/// 公告源地址。当前指向参照方后端（实测可达）；后续可替换为自有公告源。
const PING_URL = "https://tiez.name666.top/api/v1/ping";
const CHECK_INTERVAL = 6 * 60 * 60 * 1000;
const FETCH_TIMEOUT = 5000;

/** 简化 SemVer 比较：a < b 返回 -1，相等 0，a > b 返回 1；非数字段按 0 处理。 */
function compareVersion(a: string, b: string): number {
  const pa = a.split(".").map((s) => parseInt(s, 10) || 0);
  const pb = b.split(".").map((s) => parseInt(s, 10) || 0);
  const len = Math.max(pa.length, pb.length);
  for (let i = 0; i < len; i += 1) {
    const x = pa[i] ?? 0;
    const y = pb[i] ?? 0;
    if (x !== y) return x < y ? -1 : 1;
  }
  return 0;
}

function matchesVersion(item: Announcement, version: string): boolean {
  if (item.versionTarget && item.versionTarget !== version) return false;
  if (item.minVersion && compareVersion(version, item.minVersion) < 0) return false;
  if (item.maxVersion && compareVersion(version, item.maxVersion) > 0) return false;
  return true;
}

/** 拉取公告并按已读 id、版本区间过滤；任何失败都返回空列表，不打断主流程。 */
async function fetchAnnouncements(dismissed: string[]): Promise<Announcement[]> {
  const controller = new AbortController();
  const timer = window.setTimeout(() => controller.abort(), FETCH_TIMEOUT);
  try {
    const res = await fetch(PING_URL, { signal: controller.signal });
    if (!res.ok) throw new Error(`ping failed: ${res.status}`);
    const data = await res.json();
    const broadcasts: Announcement[] = Array.isArray(data?.broadcasts)
      ? data.broadcasts
      : [];
    let version = "";
    try {
      version = await getVersion();
    } catch {
      version = "";
    }
    return broadcasts.filter(
      (a) => !dismissed.includes(a.id) && (!version || matchesVersion(a, version))
    );
  } finally {
    window.clearTimeout(timer);
  }
}

/** 读取已读公告 id；设置不可用时回退空数组。 */
async function loadDismissed(): Promise<string[]> {
  try {
    const settings = await api.getSettings();
    return Array.isArray(settings.dismissed_announcements)
      ? settings.dismissed_announcements
      : [];
  } catch {
    return [];
  }
}

/** 把公告 id 追加到已读列表并持久化（整存设置）。 */
async function persistDismissed(id: string): Promise<void> {
  const dismissed = await loadDismissed();
  if (dismissed.includes(id)) return;
  dismissed.push(id);
  try {
    const settings = await api.getSettings();
    await api.saveSettings({ ...settings, dismissed_announcements: dismissed });
  } catch {
    /* 持久化失败仅保留本次会话内隐藏 */
  }
}

export function useAnnouncements(enabled: boolean) {
  const [announcements, setAnnouncements] = useState<Announcement[]>([]);
  const timerRef = useRef<ReturnType<typeof setInterval> | null>(null);

  const refresh = useCallback(async () => {
    if (!enabled) {
      setAnnouncements([]);
      return;
    }
    try {
      const dismissed = await loadDismissed();
      const list = await fetchAnnouncements(dismissed);
      setAnnouncements(list);
    } catch {
      setAnnouncements([]);
    }
  }, [enabled]);

  useEffect(() => {
    if (!enabled) {
      setAnnouncements([]);
      return;
    }
    void refresh();
    timerRef.current = setInterval(() => void refresh(), CHECK_INTERVAL);
    return () => {
      if (timerRef.current) clearInterval(timerRef.current);
      timerRef.current = null;
    };
  }, [enabled, refresh]);

  const dismiss = useCallback((id: string) => {
    setAnnouncements((prev) => prev.filter((a) => a.id !== id));
    void persistDismissed(id);
  }, []);

  return { announcements, dismiss };
}
