import { useEffect, useRef, useState } from "react";
import { Megaphone, X, History, RotateCcw } from "lucide-react";
import { api } from "../ipc";
import type { Announcement } from "../announcement";
import { useT } from "../i18n";

interface AnnouncementTickerProps {
  announcements: Announcement[];
  history: Announcement[];
  onDismiss: (id: string) => void;
  onRestore: (id: string) => void;
}

const TAG_LABEL: Record<Announcement["type"], string> = {
  info: "info",
  warning: "warning",
  update: "update",
  promotion: "promotion",
};

export default function AnnouncementTicker({
  announcements,
  history,
  onDismiss,
  onRestore,
}: AnnouncementTickerProps) {
  const t = useT();
  const [active, setActive] = useState(0);
  const [paused, setPaused] = useState(false);
  const [showHistory, setShowHistory] = useState(false);
  const timerRef = useRef<ReturnType<typeof setInterval> | null>(null);
  const historyIds = new Set(history.map((a) => a.id));
  const allAnnouncements = [...announcements, ...history];

  useEffect(() => {
    if (announcements.length === 0) {
      setActive(0);
      return;
    }
    if (active >= announcements.length) setActive(announcements.length - 1);
  }, [announcements, active]);

  const current = announcements[Math.min(Math.max(0, active), announcements.length - 1)];

  useEffect(() => {
    if (announcements.length <= 1 || paused || !current) return;
    const textLen =
      (current.title + current.message + (current.linkText ?? "")).length;
    // 约每秒 60 字，最短 8s，再加 3s 缓冲
    const cycleMs = Math.max(8000, Math.round(textLen / 60) * 1000) + 3000;
    timerRef.current = setInterval(() => {
      setActive((prev) => (prev + 1) % announcements.length);
    }, cycleMs);
    return () => {
      if (timerRef.current) clearInterval(timerRef.current);
    };
  }, [announcements.length, paused, current]);

  // 没有未读公告时整条隐藏，避免留下一个无文字的空背景条。
  if (announcements.length === 0) return null;

  const openLinkFor = (a: Announcement) => {
    if (!a.link) return;
    api.openExternalUrl(a.link).catch((e) => console.warn(e));
  };

  return (
    <div
      className="announcement-ticker"
      onMouseEnter={() => setPaused(true)}
      onMouseLeave={() => setPaused(false)}
    >
      {current && (
        <>
          <span className="ticker-icon">
            <Megaphone size={15} />
          </span>
          <div className="ticker-content">
            <span className={`ticker-tag ${current.type}`}>
              {TAG_LABEL[current.type]}
            </span>
            <span
              className="ticker-text"
              style={current.textColor ? { color: current.textColor } : undefined}
            >
              <strong>{current.title}:</strong> {current.message}
            </span>
            {current.link && (
              <button
                type="button"
                className="ticker-link"
                style={current.textColor ? { color: current.textColor } : undefined}
                onClick={() => openLinkFor(current)}
              >
                [{current.linkText || "LINK"}]
              </button>
            )}
          </div>
          {announcements.length > 1 && (
            <span className="ticker-count" title={`${active + 1}/${announcements.length}`}>
              {active + 1}/{announcements.length}
            </span>
          )}
        </>
      )}
      <button
        type="button"
        className="ticker-history"
        title={t("announcement.history")}
        aria-label={t("announcement.history")}
        onClick={() => setShowHistory((v) => !v)}
      >
        <History size={15} />
      </button>
      {current && (
        <button
          type="button"
          className="ticker-close"
          title={t("announcement.close")}
          aria-label={t("announcement.close")}
          onClick={() => onDismiss(current.id)}
        >
          <X size={15} />
        </button>
      )}
      {showHistory && (
        <div className="announcement-history">
          {allAnnouncements.length === 0 ? (
            <div className="announcement-history__empty">
              {t("announcement.historyEmpty")}
            </div>
          ) : (
            allAnnouncements.map((a) => (
              <div
                key={a.id}
                className={`announcement-history__item${
                  historyIds.has(a.id) ? " is-read" : ""
                }`}
              >
                <span className={`ticker-tag ${a.type}`}>
                  {TAG_LABEL[a.type]}
                </span>
                <div className="announcement-history__body">
                  <strong>{a.title}</strong>
                  <p>{a.message}</p>
                  {a.link && (
                    <button
                      type="button"
                      className="ticker-link"
                      onClick={() => openLinkFor(a)}
                    >
                      [{a.linkText || "LINK"}]
                    </button>
                  )}
                </div>
                {historyIds.has(a.id) && (
                  <button
                    type="button"
                    className="announcement-history__restore"
                    title={t("announcement.restore")}
                    aria-label={t("announcement.restore")}
                    onClick={() => onRestore(a.id)}
                  >
                    <RotateCcw size={13} />
                  </button>
                )}
              </div>
            ))
          )}
        </div>
      )}
    </div>
  );
}
