import { useEffect, useState } from "react";
import { Search, Star } from "lucide-react";
import { api } from "../../shared/ipc";
import { useT } from "../../shared/i18n";

const GROUPS: { key: string; name: string; emojis: string[] }[] = [
  {
    key: "emoji.group.face",
    name: "表情",
    emojis: ["😀", "😂", "😄", "😅", "🤣", "😊", "😍", "😘", "😜", "🤔", "😎", "😭", "😤", "🥳", "😴", "🤗"],
  },
  {
    key: "emoji.group.gesture",
    name: "手势",
    emojis: ["👍", "👎", "👏", "🙌", "👌", "✌️", "🤞", "👋", "💪", "🙏", "🖐️", "✍️", "🤙", "👊", "✋", "🤟"],
  },
  {
    key: "emoji.group.heart",
    name: "爱心",
    emojis: ["❤️", "🧡", "💛", "💚", "💙", "💜", "🖤", "💖", "💕", "💗", "💓", "💞", "🌹", "💘", "💝", "🫶"],
  },
  {
    key: "emoji.group.symbol",
    name: "符号",
    emojis: ["⭐", "✨", "🔥", "🎉", "💯", "⚡", "🌈", "☀️", "🌙", "☁️", "❓", "❗", "💫", "🌀", "🔔", "💬"],
  },
  {
    key: "emoji.group.animal",
    name: "动物",
    emojis: ["🐶", "🐱", "🐰", "🦊", "🐻", "🐼", "🐨", "🦁", "🐯", "🐸", "🐵", "🦉", "🦋", "🐝", "🐢", "🐙"],
  },
  {
    key: "emoji.group.food",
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
  const tr = useT();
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
          title={fav ? tr("emoji.favorited") : tr("emoji.insertTip")}
        >
          {emoji}
        </button>
        <button
          className={`emoji-fav ${fav ? "on" : ""}`}
          onClick={() => toggleFavorite(emoji)}
          title={fav ? tr("action.unfavorite") : tr("action.favorite")}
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
          placeholder={tr("emoji.searchPlaceholder")}
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
      </div>

      {favorites.length > 0 && !q && (
        <div className="emoji-group">
          <div className="emoji-group__name">{tr("emoji.favorites")}</div>
          <div className="emoji-grid">{favorites.map(renderCell)}</div>
        </div>
      )}

      {GROUPS.map((g) => {
        if (!matchGroup(g.name, g.emojis)) return null;
        const list = q ? g.emojis.filter((e) => e.includes(q)) : g.emojis;
        if (list.length === 0) return null;
        return (
          <div className="emoji-group" key={g.name}>
            <div className="emoji-group__name">{tr(g.key)}</div>
            <div className="emoji-grid">{list.map(renderCell)}</div>
          </div>
        );
      })}
    </div>
  );
}
