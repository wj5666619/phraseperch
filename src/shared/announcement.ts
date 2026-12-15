import { useEffect, useState, useCallback } from "react";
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

/**
 * 自有内置公告清单。内容完全由本应用维护，不依赖任何远程后端；
 * 后续如需新增公告，在此数组追加即可。
 */
const BUILTIN_ANNOUNCEMENTS: Announcement[] = [
  {
    id: "ph-welcome",
    type: "info",
    title: "欢迎使用纳言 PhrasePerch",
    message: "复制内容会自动留存到历史列表，点击条目即可粘贴；在设置中可调整去重、快捷键与外观。",
    link: "https://github.com/wj5666619/phraseperch",
    linkText: "项目主页",
  },
  {
    id: "ph-tips-entry",
    type: "info",
    title: "使用小贴士",
    message: "在条目上右键可固定、收藏、加入队列；用快捷键唤起窗口即可快速定位历史内容。",
  },
];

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
  const [history, setHistory] = useState<Announcement[]>([]);

  const refresh = useCallback(async () => {
    if (!enabled) {
      setAnnouncements([]);
      setHistory([]);
      return;
    }
    try {
      const dismissed = await loadDismissed();
      setAnnouncements(
        BUILTIN_ANNOUNCEMENTS.filter((a) => !dismissed.includes(a.id))
      );
      setHistory(
        BUILTIN_ANNOUNCEMENTS.filter((a) => dismissed.includes(a.id))
      );
    } catch {
      setAnnouncements([]);
      setHistory([]);
    }
  }, [enabled]);

  useEffect(() => {
    if (!enabled) {
      setAnnouncements([]);
      setHistory([]);
      return;
    }
    void refresh();
  }, [enabled, refresh]);

  const dismiss = useCallback((id: string) => {
    setAnnouncements((prev) => prev.filter((a) => a.id !== id));
    setHistory((prev) =>
      prev.some((a) => a.id === id)
        ? prev
        : [...BUILTIN_ANNOUNCEMENTS.filter((a) => a.id === id)]
    );
    void persistDismissed(id);
  }, []);

  // 重新查看：从已读列表移除，恢复为未读展示。
  const restore = useCallback(async (id: string) => {
    try {
      const dismissed = await loadDismissed();
      const next = dismissed.filter((x) => x !== id);
      const settings = await api.getSettings();
      await api.saveSettings({ ...settings, dismissed_announcements: next });
    } catch {
      /* 持久化失败仅保留本次会话状态 */
    }
    void refresh();
  }, [refresh]);

  return { announcements, history, dismiss, restore };
}
