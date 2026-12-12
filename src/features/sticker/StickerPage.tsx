import { useCallback, useEffect, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { getCurrentWindow, LogicalSize } from "@tauri-apps/api/window";
import { save } from "@tauri-apps/plugin-dialog";
import {
  Copy,
  Download,
  RotateCw,
  FlipHorizontal,
  Pin,
  PinOff,
  RotateCcw,
  Minus,
  Plus,
  X,
} from "lucide-react";
import { api } from "../../shared/ipc";
import type { ClipboardEntry } from "../../shared/types";
import { I18nProvider, normalizeLang, useT, type Lang } from "../../shared/i18n";

function stickerId(): number {
  const m = window.location.hash.match(/#sticker\/(\d+)/);
  return m ? Number(m[1]) : NaN;
}

const MAX_W = 960;
const MAX_H = 720;
const PAD = 20;

function StickerInner() {
  const t = useT();
  const id = stickerId();
  const win = getCurrentWindow();

  const [entry, setEntry] = useState<ClipboardEntry | null>(null);
  const [error, setError] = useState("");
  const [scale, setScale] = useState(1);
  const [opacity, setOpacity] = useState(1);
  const [rotation, setRotation] = useState(0);
  const [flipped, setFlipped] = useState(false);
  const [alwaysOnTop, setAlwaysOnTop] = useState(true);
  const [toast, setToast] = useState<string | null>(null);

  const imgRef = useRef<HTMLImageElement | null>(null);
  const toastTimer = useRef<number | null>(null);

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

  const showToast = useCallback((msg: string) => {
    setToast(msg);
    if (toastTimer.current) window.clearTimeout(toastTimer.current);
    toastTimer.current = window.setTimeout(() => setToast(null), 1200);
  }, []);

  const close = useCallback(() => {
    void win.close();
  }, [win]);

  // 窗口移动 / 缩放后防抖上报几何，供下次开窗恢复
  useEffect(() => {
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
  }, [win, id]);

  const fitWindow = useCallback(() => {
    const img = imgRef.current;
    if (!img) return;
    const nw = img.naturalWidth;
    const nh = img.naturalHeight;
    if (!nw || !nh) return;
    let w = nw;
    let h = nh;
    if (w > MAX_W || h > MAX_H) {
      const k = Math.min(MAX_W / w, MAX_H / h);
      w = Math.round(w * k);
      h = Math.round(h * k);
    }
    w = Math.max(w, 100);
    h = Math.max(h, 80);
    win.setSize(new LogicalSize(w + PAD, h + PAD)).catch(() => {});
  }, [win]);

  const reset = useCallback(() => {
    setRotation(0);
    setFlipped(false);
    setOpacity(1);
    setScale(1);
    fitWindow();
    showToast("100%");
  }, [fitWindow, showToast]);

  const rotate = useCallback(() => setRotation((r) => (r + 90) % 360), []);

  const copyImage = useCallback(async () => {
    const img = imgRef.current;
    if (!img) return;
    try {
      const canvas = document.createElement("canvas");
      canvas.width = img.naturalWidth || img.width;
      canvas.height = img.naturalHeight || img.height;
      const ctx = canvas.getContext("2d");
      if (!ctx) return;
      ctx.drawImage(img, 0, 0);
      const blob = await new Promise<Blob | null>((resolve) =>
        canvas.toBlob(resolve, "image/png")
      );
      if (blob) {
        await navigator.clipboard.write([
          new ClipboardItem({ "image/png": blob }),
        ]);
        showToast(t("sticker.copied"));
      }
    } catch {
      /* 剪贴板不可用时静默 */
    }
  }, [showToast, t]);

  const saveImage = useCallback(async () => {
    const path = await save({
      filters: [{ name: "Images", extensions: ["png", "jpg", "jpeg", "webp"] }],
      defaultPath: `sticker-${Date.now()}.png`,
    });
    if (typeof path !== "string" || !path) return;
    try {
      await api.saveStickerImage(id, path);
      showToast(t("sticker.saved"));
    } catch {
      showToast(t("sticker.saveFailed"));
    }
  }, [id, showToast, t]);

  const togglePin = useCallback(async () => {
    const next = !alwaysOnTop;
    try {
      await win.setAlwaysOnTop(next);
      setAlwaysOnTop(next);
    } catch {
      /* 置顶切换失败保持现状 */
    }
  }, [win, alwaysOnTop]);

  // 快捷键：Esc 关闭、空格重置、Ctrl+C 复制、Ctrl+S 另存、1/2/3/4 透明度、R 旋转
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        close();
      } else if (e.key === " ") {
        e.preventDefault();
        reset();
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "c") {
        e.preventDefault();
        void copyImage();
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s") {
        e.preventDefault();
        void saveImage();
      } else if (e.key === "1") setOpacity(0.25);
      else if (e.key === "2") setOpacity(0.5);
      else if (e.key === "3") setOpacity(0.75);
      else if (e.key === "4") setOpacity(1);
      else if (e.key === "r" || e.key === "R") rotate();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [close, reset, copyImage, saveImage, rotate]);

  const onWheel = (e: React.WheelEvent) => {
    if (e.shiftKey) {
      const delta = e.deltaY > 0 ? -0.05 : 0.05;
      setOpacity((o) => Math.min(1, Math.max(0.2, +(o + delta).toFixed(2))));
      return;
    }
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
  const transform = `rotate(${rotation}deg) scaleX(${flipped ? -1 : 1}) scale(${scale})`;

  return (
    <div className="sticker" style={{ opacity }} onWheel={onWheel}>
      {toast && <div className="sticker__toast">{toast}</div>}
      <img
        ref={imgRef}
        className="sticker__img"
        src={src}
        draggable={false}
        style={{ transform }}
        alt={entry.preview}
        onLoad={fitWindow}
        onError={() => setError(t("sticker.loadFailed"))}
      />
      <div className="sticker__bar">
        <button
          className="sticker__btn"
          title={t("sticker.copy")}
          onClick={() => void copyImage()}
        >
          <Copy size={13} />
        </button>
        <button
          className="sticker__btn"
          title={t("sticker.save")}
          onClick={() => void saveImage()}
        >
          <Download size={13} />
        </button>
        <span className="sticker__divider" />
        <button className="sticker__btn" title={t("sticker.rotate")} onClick={rotate}>
          <RotateCw size={13} />
        </button>
        <button
          className={`sticker__btn ${flipped ? "active" : ""}`}
          title={t("sticker.flip")}
          onClick={() => setFlipped((f) => !f)}
        >
          <FlipHorizontal size={13} />
        </button>
        <button
          className={`sticker__btn ${alwaysOnTop ? "active" : ""}`}
          title={alwaysOnTop ? t("sticker.unpin") : t("sticker.pin")}
          onClick={() => void togglePin()}
        >
          {alwaysOnTop ? <Pin size={13} /> : <PinOff size={13} />}
        </button>
        <button className="sticker__btn" title={t("sticker.reset")} onClick={reset}>
          <RotateCcw size={13} />
        </button>
        <span className="sticker__divider" />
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
