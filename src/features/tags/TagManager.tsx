import { useEffect, useState } from "react";
import { Pencil, Plus, X } from "lucide-react";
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
  const [newName, setNewName] = useState("");
  const [renaming, setRenaming] = useState<string | null>(null);
  const [renameValue, setRenameValue] = useState("");
  const [error, setError] = useState("");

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

  const commitCreate = async () => {
    const name = newName.trim();
    if (!name) {
      setError(tr("tag.emptyName"));
      return;
    }
    if (tags.includes(name)) {
      setError(tr("tag.duplicate"));
      return;
    }
    await api.addTag(name);
    setNewName("");
    setError("");
    refresh();
    onChanged();
  };

  const startRename = (tag: string) => {
    setRenaming(tag);
    setRenameValue(tag);
    setError("");
  };

  const commitRename = async (old: string) => {
    const next = renameValue.trim();
    if (!next) {
      setError(tr("tag.emptyName"));
      return;
    }
    if (next !== old && tags.includes(next)) {
      setError(tr("tag.duplicate"));
      return;
    }
    await api.renameTag(old, next);
    setRenaming(null);
    setError("");
    refresh();
    onChanged();
  };

  const remove = async (tag: string) => {
    await api.removeTag(tag);
    refresh();
    onChanged();
  };

  return (
    <div className="tag-manager">
      <div className="tag-manager__new">
        <input
          value={newName}
          placeholder={tr("tag.newPlaceholder")}
          onChange={(e) => setNewName(e.target.value)}
          onKeyDown={(e) => {
            if (e.nativeEvent.isComposing) return;
            if (e.key === "Enter") commitCreate();
          }}
        />
        <button className="btn" onClick={commitCreate}>
          <Plus size={14} /> {tr("action.newTag")}
        </button>
      </div>
      {error && <div className="tag-manager__error">{error}</div>}

      {tags.length === 0 && !error && (
        <div className="panel-empty">{tr("state.emptyTags")}</div>
      )}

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
            {renaming === t ? (
              <input
                autoFocus
                className="tag-rename__input"
                value={renameValue}
                onChange={(e) => setRenameValue(e.target.value)}
                onClick={(e) => e.stopPropagation()}
                onKeyDown={(e) => {
                  if (e.nativeEvent.isComposing) return;
                  if (e.key === "Enter") commitRename(t);
                  if (e.key === "Escape") setRenaming(null);
                }}
              />
            ) : (
              <span className="tag-chip" style={tagStyle(t)}>
                {t}
              </span>
            )}
            <span className="tag-manager__count">{countOf(t)}</span>
            <button
              className="icon-btn"
              title={tr("action.rename")}
              onClick={(e) => {
                e.stopPropagation();
                startRename(t);
              }}
            >
              <Pencil size={13} />
            </button>
            <button
              className="icon-btn"
              onClick={(e) => {
                e.stopPropagation();
                remove(t);
              }}
            >
              <X size={14} />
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
