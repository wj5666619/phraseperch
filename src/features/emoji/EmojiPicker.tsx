import { useEffect, useMemo, useRef, useState } from "react";
import { Smile, Search } from "lucide-react";
import { useT } from "../../shared/i18n";
import { api } from "../../shared/ipc";
import { EMOJI_GROUPS } from "../../shared/emoji";

interface EmojiPickerProps {
  open: boolean;
  onClose: () => void;
}

export default function EmojiPicker({ open, onClose }: EmojiPickerProps) {
  const t = useT();
  const [query, setQuery] = useState("");
  const [group, setGroup] = useState(EMOJI_GROUPS[0].key);
  const [copied, setCopied] = useState<string | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (open) {
      setQuery("");
      setCopied(null);
      setTimeout(() => inputRef.current?.focus(), 60);
    }
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onClose]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) {
      return EMOJI_GROUPS.filter((g) => g.key === group);
    }
    return EMOJI_GROUPS.map((g) => ({
      ...g,
      emojis: g.emojis.filter(
        (e) => g.label.toLowerCase().includes(q) || e.includes(q)
      ),
    })).filter((g) => g.emojis.length > 0);
  }, [query, group]);

  const pick = async (emoji: string) => {
    try {
      await api.copyText(emoji);
      setCopied(emoji);
    } catch {
      /* 复制失败不打断选择 */
    }
  };

  if (!open) return null;

  return (
    <div className="modal-overlay" onClick={onClose}>
      <div
        className="emoji-panel"
        role="dialog"
        aria-modal="true"
        aria-label={t("emoji.title")}
        onClick={(e) => e.stopPropagation()}
      >
        <div className="emoji-panel__head">
          <Smile size={18} />
          <span className="emoji-panel__title">{t("emoji.title")}</span>
          <div className="emoji-panel__search">
            <Search size={14} />
            <input
              ref={inputRef}
              type="search"
              value={query}
              placeholder={t("emoji.search")}
              onChange={(e) => setQuery(e.target.value)}
            />
          </div>
        </div>

        {!query.trim() && (
          <div className="emoji-panel__tabs">
            {EMOJI_GROUPS.map((g) => (
              <button
                key={g.key}
                className={`emoji-tab${g.key === group ? " active" : ""}`}
                onClick={() => setGroup(g.key)}
              >
                {g.label}
              </button>
            ))}
          </div>
        )}

        <div className="emoji-panel__grid">
          {filtered.flatMap((g) =>
            g.emojis.map((e) => (
              <button
                key={`${g.key}-${e}`}
                className="emoji-cell"
                onClick={() => pick(e)}
                title={e}
              >
                {e}
              </button>
            ))
          )}
        </div>

        <div className="emoji-panel__foot">
          {copied ? (
            <span className="emoji-panel__copied">
              {t("emoji.copied")} {copied}
            </span>
          ) : (
            <span className="emoji-panel__hint">{t("emoji.hint")}</span>
          )}
        </div>
      </div>
    </div>
  );
}
