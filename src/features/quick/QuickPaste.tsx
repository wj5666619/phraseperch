import { useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Search, X, CornerDownLeft } from "lucide-react";
import { api } from "../../shared/ipc";
import type { ClipboardEntry } from "../../shared/types";

/**
 * 迷你快捷粘贴窗（`index.html#quick`）：
 * 全局热键唤起 → 输入即筛 → ↑↓ 选择 → Enter 直接粘贴到前台程序。
 *
 * 刻意做成很轻的一页：不加载主界面那套 hooks、设置与虚拟列表，
 * 查询走同一个 `list_entries`，粘贴走同一个 `paste_entry`（后端会先隐藏本窗再注入按键）。
 */
const ZH = !(typeof navigator !== "undefined" && navigator.language.toLowerCase().startsWith("en"));
const L = {
  placeholder: ZH ? "搜一条，回车粘贴…" : "Search, Enter to paste…",
  empty: ZH ? "没有匹配的条目" : "No matching entries",
  hint: ZH ? "↑↓ 选择 · Enter 粘贴 · Ctrl+Enter 只复制 · Esc 关闭" : "↑↓ select · Enter paste · Ctrl+Enter copy · Esc close",
};

const TYPE_LABEL: Record<string, string> = {
  text: ZH ? "文字" : "Text",
  link: "URL",
  image: ZH ? "图片" : "Image",
  file: ZH ? "文件" : "File",
  code: ZH ? "代码" : "Code",
  otp: ZH ? "验证码" : "OTP",
  video: ZH ? "视频" : "Video",
  rich_text: ZH ? "格式" : "Rich",
};

export default function QuickPaste() {
  const [kw, setKw] = useState("");
  const [rows, setRows] = useState<ClipboardEntry[]>([]);
  const [active, setActive] = useState(0);
  const [loaded, setLoaded] = useState(false);
  const inputRef = useRef<HTMLInputElement>(null);

  const load = async (q: string) => {
    try {
      const list = await api.listEntries({ search: q.trim() || undefined, limit: 30 });
      setRows(list);
      setActive(0);
    } catch {
      setRows([]);
    } finally {
      setLoaded(true);
    }
  };

  // 输入防抖：120ms 足够吃掉连打，又不会让人觉得卡
  useEffect(() => {
    const h = window.setTimeout(() => void load(kw), 120);
    return () => window.clearTimeout(h);
  }, [kw]);

  useEffect(() => {
    inputRef.current?.focus();
  }, []);

  // 每次唤出都重置：清空输入、重载列表、把焦点放回输入框
  useEffect(() => {
    const un = listen("quick-focus", () => {
      setKw("");
      setActive(0);
      setLoaded(false);
      void load("");
      inputRef.current?.focus();
      inputRef.current?.select();
    });
    return () => {
      un.then((f) => f()).catch(() => {});
    };
  }, []);

  // 失焦即收起：点别处、Alt+Tab 走了就不用再回来按 Esc
  useEffect(() => {
    const win = getCurrentWindow();
    let un: (() => void) | undefined;
    win
      .onFocusChanged(({ payload }) => {
        if (!payload) void api.quickHide();
      })
      .then((f) => {
        un = f;
      })
      .catch(() => {});
    return () => un?.();
  }, []);

  const paste = async () => {
    const row = rows[active];
    if (!row) return;
    try {
      // 后端先隐藏窗口再注入按键，焦点自然会回前台程序
      await api.pasteEntry(row.id, false);
      await api.quickHide();
    } catch {
      /* 失败就把窗口留着，用户能看见自己选的还是那条 */
    }
  };

  const copy = async () => {
    const row = rows[active];
    if (!row) return;
    try {
      await api.copyToClipboard(row.id, false);
      await api.quickHide();
    } catch {
      /* 同上 */
    }
  };

  const onKey = (e: React.KeyboardEvent) => {
    if (e.key === "ArrowDown") {
      e.preventDefault();
      setActive((i) => Math.min(rows.length - 1, i + 1));
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      setActive((i) => Math.max(0, i - 1));
    } else if (e.key === "Enter") {
      e.preventDefault();
      if (e.ctrlKey || e.metaKey) void copy();
      else void paste();
    } else if (e.key === "Escape") {
      e.preventDefault();
      void api.quickHide();
    }
  };

  const shown = useMemo(() => rows.slice(0, 12), [rows]);

  return (
    <div className="quick">
      <div className="quick__bar" data-tauri-drag-region>
        <Search size={15} />
        <input
          ref={inputRef}
          value={kw}
          placeholder={L.placeholder}
          onChange={(e) => setKw(e.target.value)}
          onKeyDown={onKey}
          spellCheck={false}
          autoComplete="off"
        />
        <button className="quick__close" title="Esc" onClick={() => api.quickHide()}>
          <X size={15} />
        </button>
      </div>

      <div className="quick__list">
        {shown.length === 0 ? (
          <div className="quick__empty">{loaded ? L.empty : "…"}</div>
        ) : (
          shown.map((row, i) => (
            <div
              key={row.id}
              className={`quick__row${i === active ? " active" : ""}`}
              onMouseEnter={() => setActive(i)}
              onMouseDown={(e) => {
                e.preventDefault();
                setActive(i);
                void paste();
              }}
            >
              <span className="quick__type">{TYPE_LABEL[row.content_type] ?? row.content_type}</span>
              <span className="quick__text">{row.preview || "—"}</span>
              <span className="quick__src">{row.source_app}</span>
            </div>
          ))
        )}
      </div>

      <div className="quick__hint">
        <CornerDownLeft size={12} /> {L.hint}
      </div>
    </div>
  );
}
