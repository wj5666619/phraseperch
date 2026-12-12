import { useEffect, useState } from "react";
import {
  X,
  Copy,
  Pin,
  Star,
  Trash2,
  Tag as TagIcon,
  StickyNote,
  AlignLeft,
  ExternalLink,
  Eye,
  EyeOff,
} from "lucide-react";
import type { ClipboardEntry } from "../../shared/types";
import { api } from "../../shared/ipc";
import { formatRelative, TYPE_META } from "../../shared/format";
import { tagStyle } from "../../shared/tagColor";
import { hasSensitiveTag } from "../../shared/sensitive";
import HtmlPreview from "../../shared/components/HtmlPreview";
import { convertFileSrc } from "@tauri-apps/api/core";

interface Props {
  entry: ClipboardEntry | null;
  onClose: () => void;
  onChanged: () => void;
  onDelete: (id: number) => void;
}

export default function DetailPane({ entry, onClose, onChanged, onDelete }: Props) {
  const [tags, setTags] = useState<string[]>([]);
  const [tagInput, setTagInput] = useState("");
  const [note, setNote] = useState("");
  const [revealed, setRevealed] = useState(false);
  const [richPreview, setRichPreview] = useState(true);

  useEffect(() => {
    api.getSettings().then((s) => setRichPreview(s.show_rich_preview !== false));
  }, []);

  useEffect(() => {
    if (entry) {
      setTags(entry.tags);
      setNote(entry.note);
      setRevealed(false);
    }
  }, [entry]);

  if (!entry) return null;
  const meta = TYPE_META[entry.content_type] ?? TYPE_META.text;
  const sensitive = hasSensitiveTag(entry.tags);
  const hidden = sensitive && !revealed;
  const imgSrc =
    entry.content_type === "image" ? convertFileSrc(entry.content) : null;
  const filePaths =
    entry.content_type === "file" || entry.content_type === "video"
      ? entry.content.split("\n").filter(Boolean)
      : [];

  const commitTags = (next: string[]) => {
    setTags(next);
    api.updateTags(entry.id, next).then(onChanged);
  };

  const addTag = () => {
    const t = tagInput.trim();
    if (!t || tags.includes(t)) return;
    commitTags([...tags, t]);
    setTagInput("");
  };

  const removeTag = (t: string) => commitTags(tags.filter((x) => x !== t));

  const saveNote = () => {
    api.updateNote(entry.id, note.trim()).then(onChanged);
  };

  return (
    <aside className="detail-pane">
      <div className="detail-pane__head">
        <span className="entry-type" style={{ color: meta.color }}>
          {entry.file_icon && (
            <img
              className="entry-type__img"
              src={convertFileSrc(entry.file_icon)}
              alt=""
            />
          )}
          {meta.label}
        </span>
        {entry.source_app && (
          <span className="entry-source" title={entry.source_app}>
            {entry.app_icon ? (
              <img
                className="source-avatar source-avatar--img"
                src={convertFileSrc(entry.app_icon)}
                alt=""
              />
            ) : (
              <span className="source-avatar">
                {entry.source_app.trim().charAt(0).toUpperCase()}
              </span>
            )}
            {entry.source_app}
          </span>
        )}
        <span className="entry-time">{formatRelative(entry.timestamp)}</span>
        <button className="icon-btn" onClick={onClose}>
          <X size={17} />
        </button>
      </div>

      <div className="detail-pane__content">
        {hidden ? (
          <div className="detail-sensitive">
            <EyeOff size={20} />
            <span>已隐藏敏感内容</span>
          </div>
        ) : imgSrc ? (
          <img className="detail-image" src={imgSrc} alt="剪贴图片" />
        ) : filePaths.length > 0 ? (
          <ul className="file-list">
            {filePaths.map((p, i) => (
              <li className="file-list__item" key={i} title={p}>
                {p}
              </li>
            ))}
          </ul>
        ) : (
          <HtmlPreview
            html={entry.html_content}
            text={entry.content}
            className="detail-pane__body"
            rich={richPreview}
          />
        )}

        <div className="detail-pane__section">
          <div className="detail-pane__section-title">
            <TagIcon size={14} /> 标签
          </div>
          <div className="tag-edit">
            {tags.map((t) => (
              <span className="tag-chip" key={t} style={tagStyle(t)}>
                {t}
                <button onClick={() => removeTag(t)}>×</button>
              </span>
            ))}
            <input
              type="text"
              placeholder="添加标签…"
              value={tagInput}
              onChange={(e) => setTagInput(e.target.value)}
              onKeyDown={(e) => e.key === "Enter" && addTag()}
            />
          </div>
        </div>

        <div className="detail-pane__section">
          <div className="detail-pane__section-title">
            <StickyNote size={14} /> 备注
          </div>
          <textarea
            rows={3}
            placeholder="写点备注…"
            value={note}
            onChange={(e) => setNote(e.target.value)}
            onBlur={saveNote}
          />
        </div>
      </div>

      <div className="detail-pane__footer">
        {sensitive && (
          <button
            className="btn"
            title={revealed ? "隐藏敏感内容" : "显示敏感内容"}
            onClick={() => setRevealed((v) => !v)}
          >
            {revealed ? <EyeOff size={15} /> : <Eye size={15} />}
            {revealed ? "隐藏" : "显示"}
          </button>
        )}
        <button className="btn" onClick={() => api.copyToClipboard(entry.id, false).then(onChanged)}>
          <Copy size={15} /> 复制
        </button>
        <button
          className="btn"
          title="仅复制纯文本内容"
          onClick={() => api.copyToClipboard(entry.id, true).then(onChanged)}
        >
          <AlignLeft size={15} /> 纯文本
        </button>
        <button
          className="btn"
          title="用系统默认应用打开（文本编辑保存后自动回写）"
          onClick={() => api.openExternal(entry.id)}
        >
          <ExternalLink size={15} /> 外部打开
        </button>
        <button
          className={`btn ${entry.is_pinned ? "active" : ""}`}
          onClick={() => api.togglePin(entry.id).then(onChanged)}
        >
          <Pin size={15} /> {entry.is_pinned ? "取消置顶" : "置顶"}
        </button>
        <button
          className={`btn ${entry.is_favorite ? "active" : ""}`}
          onClick={() => api.toggleFavorite(entry.id).then(onChanged)}
        >
          <Star size={15} /> {entry.is_favorite ? "取消收藏" : "收藏"}
        </button>
        <button className="btn btn--danger" onClick={() => onDelete(entry.id)}>
          <Trash2 size={15} /> 删除
        </button>
      </div>
    </aside>
  );
}
