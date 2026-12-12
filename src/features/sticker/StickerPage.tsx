import { useCallback, useEffect, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { getCurrentWindow, LogicalSize, PhysicalPosition, currentMonitor } from "@tauri-apps/api/window";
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
  Check,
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
const MIN_W = 80;
const MAX_WINDOW = 2560;

function StickerInner() {
  const t = useT();
  const id = stickerId();
  const win = getCurrentWindow();

  const [entry, setEntry] = useState<ClipboardEntry | null>(null);
  const [error, setError] = useState("");
  const [opacity, setOpacity] = useState(1);
  const [rotation, setRotation] = useState(0);
  const [flipped, setFlipped] = useState(false);
  const [alwaysOnTop, setAlwaysOnTop] = useState(true);
  const [copied, setCopied] = useState(false);
  const [toast, setToast] = useState<string | null>(null);

  const imgRef = useRef<HTMLImageElement | null>(null);
  const toastTimer = useRef<number | null>(null);
  // 图片原始像素尺寸与当前窗口图片区逻辑尺寸（不含 PAD）
  const natRef = useRef<{ w: number; h: number }>({ w: 0, h: 0 });
  const sizeRef = useRef<{ w: number; h: number }>({ w: 320, h: 320 });
  const opacityRef = useRef(1);
  useEffect(() => {
    opacityRef.current = opacity;
  }, [opacity]);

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

  // 按当前图片区逻辑尺寸调整窗口（含 PAD）
  const applySize = useCallback(
    (w: number, h: number) => {
      sizeRef.current = { w, h };
      win
        .setSize(new LogicalSize(w + PAD * 2, h + PAD * 2))
        .catch(() => {});
    },
    [win]
  );

  // 按原始宽高比适配到 MAX 边界，恢复初始视图
  const fitToImage = useCallback(() => {
    const { w: natW, h: natH } = natRef.current;
    if (!natW || !natH) return;
    let w = natW;
    let h = natH;
    if (w > MAX_W || h > MAX_H) {
      const k = Math.min(MAX_W / w, MAX_H / h);
      w = Math.round(w * k);
      h = Math.round(h * k);
    }
    w = Math.max(w, MIN_W);
    h = Math.max(h, 80);
    applySize(w, h);
  }, [applySize]);

  const onImageLoad = useCallback(() => {
    const img = imgRef.current;
    if (!img) return;
    natRef.current = { w: img.naturalWidth, h: img.naturalHeight };
    fitToImage();
  }, [fitToImage]);

  // 围绕窗口中心按比例缩放：直接改窗口尺寸，而非 CSS 视觉缩放；位置/尺寸限制在当前显示器工作区内
  const zoomBy = useCallback(
    async (factor: number) => {
      const { w: natW, h: natH } = natRef.current;
      if (!natW || !natH) return;
      const { w: curW, h: curH } = sizeRef.current;
      const rotated90 = (rotation / 90) % 2 !== 0;
      const ar = rotated90 ? natH / natW : natW / natH;

      let newW = Math.round(curW * factor);
      newW = Math.min(Math.max(newW, MIN_W), MAX_WINDOW);
      let newH = Math.round(newW / ar);
      if (newW === curW && newH === curH) return;

      sizeRef.current = { w: newW, h: newH };
      try {
        const sf = await win.scaleFactor();
        const mon = await currentMonitor();
        const workW = mon?.workArea.size.width ?? Infinity;
        const workH = mon?.workArea.size.height ?? Infinity;

        // 窗口物理尺寸按工作区裁剪，超出则反推逻辑尺寸
        let winW = Math.min(Math.round((newW + PAD * 2) * sf), workW);
        let winH = Math.min(Math.round((newH + PAD * 2) * sf), workH);
        if (winW < Math.round((newW + PAD * 2) * sf)) {
          newW = Math.max(MIN_W, Math.round(winW / sf) - PAD * 2);
        }
        if (winH < Math.round((newH + PAD * 2) * sf)) {
          newH = Math.max(80, Math.round(winH / sf) - PAD * 2);
        }

        const pos = await win.innerPosition();
        const dPW = Math.round((newW - curW) * sf);
        const dPH = Math.round((newH - curH) * sf);
        let newX = pos.x - Math.round(dPW / 2);
        let newY = pos.y - Math.round(dPH / 2);
        // 位置 clamp 到工作区内，避免贴纸被拖出屏幕
        const maxX = Math.max(0, workW - winW);
        const maxY = Math.max(0, workH - winH);
        newX = Math.min(Math.max(newX, 0), maxX);
        newY = Math.min(Math.max(newY, 0), maxY);

        await win.setSize(new LogicalSize(newW + PAD * 2, newH + PAD * 2));
        await win.setPosition(new PhysicalPosition(newX, newY));
        const base = rotated90 ? natH : natW;
        const pct = Math.round((newW / base) * 100);
        showToast(`${pct}%`);
      } catch {
        /* 调窗失败保持现状 */
      }
    },
    [win, rotation, showToast]
  );

  const reset = useCallback(() => {
    setRotation(0);
    setFlipped(false);
    setOpacity(1);
    fitToImage();
    showToast("100%");
  }, [fitToImage, showToast]);

  const rotate = useCallback(() => {
    setRotation((r) => (r + 90) % 360);
    // 90° 旋转后交换窗口宽高
    const { w, h } = sizeRef.current;
    applySize(h, w);
  }, [applySize]);

  // 透明度变更并回显百分比 toast
  const applyOpacity = useCallback((v: number) => {
    const next = Math.min(1, Math.max(0.2, v));
    setOpacity(next);
    showToast(`${Math.round(next * 100)}%`);
  }, [showToast]);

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
        setCopied(true);
        showToast(t("sticker.copied"));
        window.setTimeout(() => setCopied(false), 1500);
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
      showToast(next ? t("sticker.pin") : t("sticker.unpin"));
    } catch {
      /* 置顶切换失败保持现状 */
    }
  }, [win, alwaysOnTop, showToast, t]);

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
      } else if (e.key === "1") applyOpacity(0.25);
      else if (e.key === "2") applyOpacity(0.5);
      else if (e.key === "3") applyOpacity(0.75);
      else if (e.key === "4") applyOpacity(1);
      else if (e.key === "r" || e.key === "R") rotate();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [close, reset, copyImage, saveImage, rotate, applyOpacity]);

  const onWheel = (e: React.WheelEvent) => {
    e.preventDefault();
    if (e.shiftKey) {
      const delta = e.deltaY > 0 ? -0.05 : 0.05;
      applyOpacity(opacityRef.current + delta);
      return;
    }
    void zoomBy(e.deltaY < 0 ? 1.08 : 0.925);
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
  const transform = `rotate(${rotation}deg) scaleX(${flipped ? -1 : 1})`;

  return (
    <div
      className="sticker"
      style={{ opacity }}
      onWheel={onWheel}
      onDoubleClick={(e) => {
        const target = e.target as HTMLElement;
        if (!target.closest("button") && !target.closest(".sticker__bar")) close();
      }}
    >
      {toast && <div className="sticker__toast">{toast}</div>}
      <img
        ref={imgRef}
        className="sticker__img"
        src={src}
        draggable={false}
        style={{ transform }}
        alt={entry.preview}
        onLoad={onImageLoad}
        onError={() => setError(t("sticker.loadFailed"))}
      />
      <div className="sticker__bar">
        <button
          className="sticker__btn"
          title={t("sticker.copy")}
          onClick={() => void copyImage()}
        >
          {copied ? <Check size={13} /> : <Copy size={13} />}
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
          onClick={() => void zoomBy(0.925)}
        >
          <Minus size={13} />
        </button>
        <button
          className="sticker__btn"
          title={t("sticker.zoomIn")}
          onClick={() => void zoomBy(1.08)}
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
