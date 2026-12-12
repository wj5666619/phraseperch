import { useEffect, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Minus, Plus, X } from "lucide-react";
import { api } from "../../shared/ipc";
import type { ClipboardEntry } from "../../shared/types";
import { I18nProvider, normalizeLang, useT, type Lang } from "../../shared/i18n";

function stickerId(): number {
  const m = window.location.hash.match(/#sticker\/(\d+)/);
  return m ? Number(m[1]) : NaN;
}

function StickerInner() {
  const t = useT();
  const id = stickerId();
  const [entry, setEntry] = useState<ClipboardEntry | null>(null);
  const [scale, setScale] = useState(1);
  const [opacity, setOpacity] = useState(1);
  const [error, setError] = useState("");

  useEffect(() => {
    if (Number.isNaN(id)) {
      setError(t("sticker.invalid"));
      return;
    }
    api
      .getEntry(id)
      .then((e) => setEntry(e))
      .catch((e) => setError(String(e)));
  }, [id, t]);

  const close = () => {
    void getCurrentWindow().close();
  };

  // 窗口移动 / 缩放后防抖上报几何，供下次开窗恢复
  useEffect(() => {
    const win = getCurrentWindow();
    let timer: number | undefined;
    const report = async () => {
      try {
        const pos = await win.outerPosition();
        const size = await win.outerSize();
        await api.saveStickerGeometry(id, pos.x, pos.y, size.width, size.height);
      } catch {
        /* 忽略几何上报失败 */
      }
    };
    const schedule = () => {
      if (timer) window.clearTimeout(timer);
      timer = window.setTimeout(report, 200);
    };
    let unlistenResized: (() => void) | undefined;
    let unlistenMoved: (() => void) | undefined;
    win.onResized(schedule).then((u) => (unlistenResized = u));
    win.onMoved(schedule).then((u) => (unlistenMoved = u));
    return () => {
      if (timer) window.clearTimeout(timer);
      unlistenResized?.();
      unlistenMoved?.();
    };
  }, []);

  const onWheel = (e: React.WheelEvent) => {
    setScale((s) => Math.min(3, Math.max(0.3, s + (e.deltaY < 0 ? 0.1 : -0.1))));
  };

  if (error) {
    return (
      <div className="sticker sticker--error">
        <span>{error}</span>
        <button className="sticker__btn sticker__close" onClick={close}>
          <X size={13} />
        </button>
      </div>
    );
  }
  if (!entry) return <div className="sticker sticker--loading" />;

  const src = convertFileSrc(entry.content);

  return (
    <div className="sticker" style={{ opacity }} onWheel={onWheel}>
      <img
        className="sticker__img"
        src={src}
        draggable={false}
        style={{ transform: `scale(${scale})` }}
        alt={entry.preview}
      />
      <div className="sticker__bar">
        <button
          className="sticker__btn"
          title={t("sticker.zoomOut")}
          onClick={() => setScale((s) => Math.max(0.3, s - 0.1))}
        >
          <Minus size={13} />
        </button>
        <button
          className="sticker__btn"
          title={t("sticker.zoomIn")}
          onClick={() => setScale((s) => Math.min(3, s + 0.1))}
        >
          <Plus size={13} />
        </button>
        <input
          className="sticker__opacity"
          type="range"
          min={0.2}
          max={1}
          step={0.05}
          value={opacity}
          title={t("sticker.opacity")}
          onChange={(e) => setOpacity(Number(e.target.value))}
        />
        <button className="sticker__btn sticker__close" title={t("sticker.close")} onClick={close}>
          <X size={13} />
        </button>
      </div>
    </div>
  );
}

export default function StickerPage() {
  const [lang, setLang] = useState<Lang>("zh");
  useEffect(() => {
    api.getSettings().then((s) => setLang(normalizeLang(s.language)));
  }, []);
  return (
    <I18nProvider lang={lang}>
      <StickerInner />
    </I18nProvider>
  );
}
