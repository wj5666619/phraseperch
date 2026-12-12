import { useCallback, useEffect, useState } from "react";
import { Pin, PinOff, X, Locate, Trash2 } from "lucide-react";
import { api } from "../../shared/ipc";
import type { StickerInfo } from "../../shared/types";
import { useT } from "../../shared/i18n";

export default function StickerManager() {
  const tr = useT();
  const [stickers, setStickers] = useState<StickerInfo[]>([]);

  const refresh = useCallback(async () => {
    try {
      const list = await api.listStickers();
      setStickers(list);
    } catch {
      /* 列表读取失败保持现状 */
    }
  }, []);

  useEffect(() => {
    refresh();
    const timer = window.setInterval(refresh, 2000);
    return () => window.clearInterval(timer);
  }, [refresh]);

  const focus = (label: string) => void api.focusSticker(label);

  const togglePin = async (label: string) => {
    try {
      const next = await api.toggleStickerPin(label);
      setStickers((cur) =>
        cur.map((s) => (s.label === label ? { ...s, alwaysOnTop: next } : s))
      );
    } catch {
      /* 置顶切换失败保持现状 */
    }
  };

  const closeOne = async (label: string) => {
    await api.closeSticker(label);
    refresh();
  };

  const closeAll = async () => {
    await api.closeAllStickers();
    refresh();
  };

  if (stickers.length === 0) {
    return <div className="panel-empty">{tr("sticker.manager.empty")}</div>;
  }

  const countText = tr("sticker.manager.count").replace("{n}", String(stickers.length));

  return (
    <div className="sticker-manager">
      <div className="sticker-manager__head">
        <span className="sticker-manager__count">{countText}</span>
        <button className="btn btn--danger" onClick={closeAll}>
          <Trash2 size={13} /> {tr("sticker.manager.closeAll")}
        </button>
      </div>
      {/* 后续可按条目标签/分组分段陈列（分组视图为后续迭代项） */}
      <div className="sticker-manager__list">
        {stickers.map((s) => (
          <div key={s.label} className="sticker-manager__item" onClick={() => focus(s.label)}>
            <button
              className={`sticker-manager__pin ${s.alwaysOnTop ? "active" : ""}`}
              title={s.alwaysOnTop ? tr("sticker.unpin") : tr("sticker.pin")}
              onClick={(e) => {
                e.stopPropagation();
                void togglePin(s.label);
              }}
            >
              {s.alwaysOnTop ? <Pin size={13} /> : <PinOff size={13} />}
            </button>
            <span className="sticker-manager__preview" title={s.preview}>
              {s.preview || `#${s.entryId}`}
            </span>
            <button
              className="icon-btn"
              title={tr("sticker.manager.focus")}
              onClick={(e) => {
                e.stopPropagation();
                focus(s.label);
              }}
            >
              <Locate size={13} />
            </button>
            <button
              className="icon-btn sticker-manager__close"
              title={tr("sticker.manager.close")}
              onClick={(e) => {
                e.stopPropagation();
                void closeOne(s.label);
              }}
            >
              <X size={13} />
            </button>
          </div>
        ))}
      </div>
    </div>
  );
}
