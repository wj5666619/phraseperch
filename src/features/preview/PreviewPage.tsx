import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { convertFileSrc } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { X, Pin, PinOff, Copy, Check, ClipboardPaste } from "lucide-react";
import { api } from "../../shared/ipc";
import type { ClipboardEntry } from "../../shared/types";
import { I18nProvider, normalizeLang, useT, type Lang } from "../../shared/i18n";
import { formatRelative } from "../../shared/format";

const PREVIEW_LIMIT = 20;

function PreviewInner() {
  const t = useT();
  const win = getCurrentWindow();
  const [entries, setEntries] = useState<ClipboardEntry[]>([]);
  const [lang, setLang] = useState<Lang>("zh");
  const [alwaysOnTop, setAlwaysOnTop] = useState(true);
  const [copiedId, setCopiedId] = useState<number | null>(null);
  const activeRef = useRef(true);

  const reload = useCallback(async () => {
    try {
      const list = await api.listEntries({ limit: PREVIEW_LIMIT, sort_desc: true });
      setEntries(list);
    } catch {
      /* 刷新失败保持现状 */
    }
  }, []);

  // 条目增删改事件增量同步，避免常驻小窗高频全量轮询。
  useEffect(() => {
    let unAdded: (() => void) | undefined;
    let unUpdated: (() => void) | undefined;
    let unRemoved: (() => void) | undefined;
    let unCleared: (() => void) | undefined;
    listen<ClipboardEntry>("entry-added", (e) =>
      setEntries((prev) =>
        prev.some((p) => p.id === e.payload.id)
          ? prev
          : [e.payload, ...prev].slice(0, PREVIEW_LIMIT)
      )
    ).then((u) => (unAdded = u));
    listen<ClipboardEntry>("entry-updated", (e) =>
      setEntries((prev) => prev.map((p) => (p.id === e.payload.id ? e.payload : p)))
    ).then((u) => (unUpdated = u));
    listen<number>("entry-removed", (e) =>
      setEntries((prev) => prev.filter((p) => p.id !== e.payload))
    ).then((u) => (unRemoved = u));
    listen("history-cleared", () => setEntries([])).then((u) => (unCleared = u));
    return () => {
      unAdded?.();
      unUpdated?.();
      unRemoved?.();
      unCleared?.();
    };
  }, []);

  // 窗口焦点跟踪：失焦暂停轮询，聚焦时立即拉取一次，减少后台 IPC 与内存占用。
  useEffect(() => {
    const un = win.onFocusChanged((focused) => {
      activeRef.current = focused.payload;
      if (focused.payload) void reload();
    });
    return () => {
      void un;
    };
  }, [win, reload]);

  useEffect(() => {
    api.getSettings().then((s) => setLang(normalizeLang(s.language)));
    void reload();
    const timer = window.setInterval(() => {
      if (activeRef.current) void reload();
    }, 5000);
    return () => window.clearInterval(timer);
  }, [reload]);

  const close = useCallback(() => {
    void api.closePreview();
  }, []);

  const copy = useCallback(
    async (entry: ClipboardEntry) => {
      await api.copyToClipboard(entry.id, false);
      setCopiedId(entry.id);
      window.setTimeout(() => setCopiedId(null), 1200);
    },
    []
  );

  const paste = useCallback(async (entry: ClipboardEntry) => {
    await api.pasteEntry(entry.id, false);
    close();
  }, [close]);

  const togglePin = useCallback(async () => {
    const next = !alwaysOnTop;
    try {
      await win.setAlwaysOnTop(next);
      setAlwaysOnTop(next);
    } catch {
      /* 置顶切换失败保持现状 */
    }
  }, [win, alwaysOnTop]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        close();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [close]);

  const renderThumb = (entry: ClipboardEntry) => {
    const src = entry.content_type === "image" ? entry.content : entry.thumbnail ?? "";
    if (!src) return null;
    return <img className="preview-card__thumb" src={convertFileSrc(src)} alt={entry.preview} loading="lazy" />;
  };

  return (
    <div className="preview">
      <div className="preview__bar">
        <span className="preview__title">{t("preview.title")}</span>
        <div className="preview__actions">
          <button
            type="button"
            className={`preview__btn ${alwaysOnTop ? "active" : ""}`}
            title={alwaysOnTop ? t("sticker.unpin") : t("sticker.pin")}
            onClick={togglePin}
          >
            {alwaysOnTop ? <PinOff size={13} /> : <Pin size={13} />}
          </button>
          <button type="button" className="preview__btn" title={t("sticker.close")} onClick={close}>
            <X size={13} />
          </button>
        </div>
      </div>
      <div className="preview__list">
        {entries.length === 0 && <div className="preview__empty">{t("preview.empty")}</div>}
        {entries.map((entry) => (
          <div
            key={entry.id}
            className="preview-card"
            onClick={() => void copy(entry)}
            onDoubleClick={() => void paste(entry)}
            title={entry.preview}
          >
            {renderThumb(entry)}
            <div className="preview-card__body">
              <span className="preview-card__preview">{entry.preview}</span>
              <span className="preview-card__meta">
                {formatRelative(entry.timestamp, lang)}
              </span>
            </div>
            <div className="preview-card__ops">
              <button
                type="button"
                className="preview-card__op"
                title={t("action.copy")}
                onClick={(e) => {
                  e.stopPropagation();
                  void copy(entry);
                }}
              >
                {copiedId === entry.id ? <Check size={13} /> : <Copy size={13} />}
              </button>
              <button
                type="button"
                className="preview-card__op"
                title={t("action.paste")}
                onClick={(e) => {
                  e.stopPropagation();
                  void paste(entry);
                }}
              >
                <ClipboardPaste size={13} />
              </button>
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}

export default function PreviewPage() {
  const [lang, setLang] = useState<Lang>("zh");
  useEffect(() => {
    api.getSettings().then((s) => setLang(normalizeLang(s.language)));
  }, []);
  return (
    <I18nProvider lang={lang}>
      <PreviewInner />
    </I18nProvider>
  );
}
