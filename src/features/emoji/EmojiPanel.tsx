import { useEffect, useState } from "react";
import { Search, Star } from "lucide-react";
import { api } from "../../shared/ipc";

const GROUPS: { name: string; emojis: string[] }[] = [
  {
    name: "表情",
    emojis: ["😀", "😂", "😄", "😅", "🤣", "😊", "😍", "😘", "😜", "🤔", "😎", "😭", "😤", "🥳", "😴", "🤗"],
  },
  {
    name: "手势",
    emojis: ["👍", "👎", "👏", "🙌", "👌", "✌️", "🤞", "👋", "💪", "🙏", "🖐️", "✍️", "🤙", "👊", "✋", "🤟"],
  },
  {
    name: "爱心",
    emojis: ["❤️", "🧡", "💛", "💚", "💙", "💜", "🖤", "💖", "💕", "💗", "💓", "💞", "🌹", "💘", "💝", "🫶"],
  },
  {
    name: "符号",
    emojis: ["⭐", "✨", "🔥", "🎉", "💯", "⚡", "🌈", "☀️", "🌙", "☁️", "❓", "❗", "💫", "🌀", "🔔", "💬"],
  },
  {
    name: "动物",
    emojis: ["🐶", "🐱", "🐰", "🦊", "🐻", "🐼", "🐨", "🦁", "🐯", "🐸", "🐵", "🦉", "🦋", "🐝", "🐢", "🐙"],
  },
  {
    name: "食物",
    emojis: ["🍎", "🍓", "🍉", "🍇", "🍑", "🍒", "🍍", "🥑", "🍔", "🍕", "🍜", "🍰", "☕", "🍵", "🥤", "🍺"],
  },
];

const FAV_KEY = "phraseperch-emoji-favorites";

function loadFavorites(): string[] {
  try {
    const raw = localStorage.getItem(FAV_KEY);
    const parsed = raw ? JSON.parse(raw) : [];
    return Array.isArray(parsed) ? parsed.filter((x) => typeof x === "string") : [];
  } catch {
    return [];
  }
}

/// 在当前聚焦的输入框/可编辑元素光标处插入；无可用输入框时返回 false。
function insertAtCursor(emoji: string): boolean {
  const el = document.activeElement as HTMLElement | null;
  if (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement) {
    const start = el.selectionStart ?? el.value.length;
    const end = el.selectionEnd ?? el.value.length;
    el.setRangeText(emoji, start, end, "end");
    el.dispatchEvent(new Event("input", { bubbles: true }));
    return true;
  }
  if (el && el.isContentEditable) {
    el.focus();
    document.execCommand("insertText", false, emoji);
    return true;
  }
  return false;
}

export default function EmojiPanel() {
  const [query, setQuery] = useState("");
  const [copied, setCopied] = useState<string>("");
  const [favorites, setFavorites] = useState<string[]>(loadFavorites);

  useEffect(() => {
    localStorage.setItem(FAV_KEY, JSON.stringify(favorites));
  }, [favorites]);

  const toggleFavorite = (emoji: string) => {
    setFavorites((prev) =>
      prev.includes(emoji) ? prev.filter((x) => x !== emoji) : [...prev, emoji]
    );
  };

  const pick = async (emoji: string) => {
    if (!insertAtCursor(emoji)) {
      await api.copyText(emoji);
    }
    setCopied(emoji);
    setTimeout(() => setCopied(""), 1200);
  };

  const q = query.trim().toLowerCase();
  const matchGroup = (name: string, emojis: string[]) =>
    !q || name.toLowerCase().includes(q) || emojis.some((e) => e.includes(q));

  const renderCell = (emoji: string) => {
    const fav = favorites.includes(emoji);
    return (
      <div className="emoji-cell" key={emoji}>
        <button
          className={`emoji-btn ${copied === emoji ? "copied" : ""}`}
          onClick={() => pick(emoji)}
          title={fav ? "已收藏" : "点击插入/复制"}
        >
          {emoji}
        </button>
        <button
          className={`emoji-fav ${fav ? "on" : ""}`}
          onClick={() => toggleFavorite(emoji)}
          title={fav ? "取消收藏" : "收藏"}
        >
          <Star size={12} fill={fav ? "currentColor" : "none"} />
        </button>
      </div>
    );
  };

  return (
    <div className="emoji-panel">
      <div className="emoji-search">
        <Search size={14} />
        <input
          type="search"
          placeholder="搜索表情…"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
      </div>

      {favorites.length > 0 && !q && (
        <div className="emoji-group">
          <div className="emoji-group__name">收藏</div>
          <div className="emoji-grid">{favorites.map(renderCell)}</div>
        </div>
      )}

      {GROUPS.map((g) => {
        if (!matchGroup(g.name, g.emojis)) return null;
        const list = q ? g.emojis.filter((e) => e.includes(q)) : g.emojis;
        if (list.length === 0) return null;
        return (
          <div className="emoji-group" key={g.name}>
            <div className="emoji-group__name">{g.name}</div>
            <div className="emoji-grid">{list.map(renderCell)}</div>
          </div>
        );
      })}
    </div>
  );
}
