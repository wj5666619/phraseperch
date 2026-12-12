import { useEffect, useState } from "react";
import { api } from "../../shared/ipc";
import type { ClipboardEntry, Settings } from "../../shared/types";
import { TAG_PALETTE, tagColor, tagStyle, setTagOverrides } from "../../shared/tagColor";
import { useT } from "../../shared/i18n";

interface Props {
  entries: ClipboardEntry[];
  activeTag: string;
  onSelectTag: (tag: string) => void;
  onChanged: () => void;
}

export default function TagManager({ entries, activeTag, onSelectTag, onChanged }: Props) {
  const tr = useT();
  const [tags, setTags] = useState<string[]>([]);
  const [settings, setSettings] = useState<Settings | null>(null);
  const [paletteOpen, setPaletteOpen] = useState<string | null>(null);

  const refresh = async () => setTags(await api.listTags());
  useEffect(() => {
    refresh();
    api.getSettings().then((s) => {
      setSettings(s);
      setTagOverrides(s.tag_colors);
    });
  }, []);

  const countOf = (tag: string) =>
    entries.filter((e) => e.tags.includes(tag)).length;

  const saveColors = (next: Record<string, string>) => {
    if (!settings) return;
    const merged = { ...settings, tag_colors: next };
    setSettings(merged);
    setTagOverrides(next);
    api.saveSettings(merged);
  };

  const applyColor = (tag: string, color: string | null) => {
    const key = tag.trim().toLowerCase();
    const next = { ...(settings?.tag_colors ?? {}) };
    if (color === null) {
      delete next[key];
    } else {
      next[key] = color;
    }
    saveColors(next);
    setPaletteOpen(null);
  };

  const remove = async (tag: string) => {
    await api.removeTag(tag);
    refresh();
    onChanged();
  };

  if (tags.length === 0) {
    return <div className="panel-empty">{tr("state.emptyTags")}</div>;
  }

  return (
    <div className="tag-manager">
      {tags.map((t) => (
        <div key={t}>
          <div
            className={`tag-manager__item ${activeTag === t ? "active" : ""}`}
            onClick={() => onSelectTag(t)}
          >
            <button
              className="tag-dot"
              title={tr("state.colorTitle")}
              style={{ background: tagColor(t) }}
              onClick={(e) => {
                e.stopPropagation();
                setPaletteOpen(paletteOpen === t ? null : t);
              }}
            />
            <span className="tag-chip" style={tagStyle(t)}>
              {t}
            </span>
            <span className="tag-manager__count">{countOf(t)}</span>
            <button
              className="icon-btn"
              onClick={(e) => {
                e.stopPropagation();
                remove(t);
              }}
            >
              ×
            </button>
          </div>
          {paletteOpen === t && (
            <div className="tag-palette">
              {TAG_PALETTE.map((c) => (
                <button
                  key={c}
                  className="tag-palette__swatch"
                  style={{ background: c }}
                  title={c}
                  onClick={(e) => {
                    e.stopPropagation();
                    applyColor(t, c);
                  }}
                />
              ))}
              <button
                className="tag-palette__reset"
                onClick={(e) => {
                  e.stopPropagation();
                  applyColor(t, null);
                }}
              >
                {tr("state.colorDefault")}
              </button>
            </div>
          )}
        </div>
      ))}
    </div>
  );
}
