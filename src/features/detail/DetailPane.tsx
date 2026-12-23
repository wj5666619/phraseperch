import { useEffect, useRef, useState } from "react";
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
  Download,
  PenLine,
} from "lucide-react";
import type { ClipboardEntry, TextFilePreview } from "../../shared/types";
import { api } from "../../shared/ipc";
import { formatRelative, TYPE_META } from "../../shared/format";
import { tagStyle } from "../../shared/tagColor";
import { hasSensitiveTag } from "../../shared/sensitive";
import HtmlPreview from "../../shared/components/HtmlPreview";
import { convertFileSrc } from "@tauri-apps/api/core";
import { save } from "@tauri-apps/plugin-dialog";
import { getVideoThumb } from "../../shared/videoThumb";
import { useT, useLang } from "../../shared/i18n";
import { playTick } from "../../shared/sound";

const I18N_TYPE_KEYS: Record<string, string> = {
  text: "filter.type.text",
  link: "filter.type.link",
  image: "filter.type.image",
  file: "filter.type.file",
  code: "filter.type.code",
  video: "filter.type.video",
  rich_text: "filter.type.richText",
  otp: "filter.type.otp",
};

interface Props {
  entry: ClipboardEntry | null;
  onClose: () => void;
  onChanged: () => void;
  onDelete: (id: number) => void;
}

export default function DetailPane({ entry, onClose, onChanged, onDelete }: Props) {
  const tr = useT();
  const lang = useLang();
  const [tags, setTags] = useState<string[]>([]);
  const [tagInput, setTagInput] = useState("");
  const [note, setNote] = useState("");
  const [revealed, setRevealed] = useState(false);
  const [richPreview, setRichPreview] = useState(true);
  const [myDeviceId, setMyDeviceId] = useState("");
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState("");
  const [pulling, setPulling] = useState(false);
  // 输入法组词状态：组词期间拦截回车，避免中文上屏被误判为提交/残留杂字。
  const composingRef = useRef(false);
  const onCompositionStart = () => {
    composingRef.current = true;
  };
  const onCompositionEnd = () => {
    composingRef.current = false;
  };
  const isComposing = (e: React.KeyboardEvent) =>
    composingRef.current || e.nativeEvent.isComposing;
  const [textPreview, setTextPreview] = useState<TextFilePreview | null>(null);
  const [videoThumb, setVideoThumb] = useState<string | null>(null);
  // 图片条目识别出的文字：按需取一次，列表不携带
  const [ocrText, setOcrText] = useState("");

  const TEXT_EXTS = [
    "txt", "md", "markdown", "json", "log", "csv", "ini", "conf", "yml",
    "yaml", "xml", "toml", "env",
  ];
  const textExt = (p: string) =>
    p.split(/[\\/]/).pop()?.split(".").pop()?.toLowerCase() ?? "";

  const EDITABLE_TYPES = ["text", "link", "code", "rich_text"];
  const canEdit = entry !== null && EDITABLE_TYPES.includes(entry.content_type);

  const copyEntry = async (plain: boolean) => {
    if (!entry) return;
    await api.copyToClipboard(entry.id, plain);
    const s = await api.getSettings().catch(() => null);
    playTick(s?.sound_feedback ?? true, s?.sound_volume ?? 0.12, 880);
    onChanged();
  };

  useEffect(() => {
    api.getSettings().then((s) => {
      setRichPreview(s.show_rich_preview !== false);
      setMyDeviceId(s.device_id);
    });
  }, []);

  useEffect(() => {
    if (entry) {
      setTags(entry.tags);
      setNote(entry.note);
      setRevealed(false);
      setEditing(false);
    }
  }, [entry]);

  // 外部纯文本文件（.txt/.md/.json 等）：读取前若干内容做只读预览。
  useEffect(() => {
    setTextPreview(null);
    if (!entry) return;
    const first = entry.content.split("\n").filter(Boolean)[0];
    if (!first) return;
    if (!(entry.content_type === "file" || entry.content_type === "video")) return;
    if (!TEXT_EXTS.includes(textExt(first))) return;
    let alive = true;
    api
      .readTextFilePreview(first)
      .then((res) => {
        if (alive) setTextPreview(res);
      })
      .catch(() => {
        if (alive) setTextPreview(null);
      });
    return () => {
      alive = false;
    };
  }, [entry]);

  // 视频条目：惰性拉取封面大图；抽帧失败回退路径列表。
  useEffect(() => {
    setVideoThumb(null);
    if (!entry || entry.content_type !== "video") return;
    const first = entry.content.split("\n").filter(Boolean)[0];
    if (!first) return;
    let alive = true;
    void getVideoThumb(first).then((src) => {
      if (alive) setVideoThumb(src);
    });
    return () => {
      alive = false;
    };
  }, [entry]);

  // 图片条目：按需取一次识别出的文字（列表不携带，省内存也省流量）。
  useEffect(() => {
    setOcrText("");
    if (!entry || entry.content_type !== "image" || entry.id <= 0) return;
    let alive = true;
    api
      .entryOcrText(entry.id)
      .then((text) => {
        if (alive) setOcrText(text);
      })
      .catch(() => {
        if (alive) setOcrText("");
      });
    return () => {
      alive = false;
    };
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
  const remoteDevice =
    entry.device_id && entry.device_id !== myDeviceId && entry.device_name
      ? entry.device_name
      : "";
  const baseName = (p: string) => p.split(/[\\/]/).pop() ?? p;
  // 跨端并入的 file/video：路径在本机不存在时降级为缺失态，不再铺长绝对路径。
  const fileMissing =
    (entry.content_type === "file" || entry.content_type === "video") &&
    entry.file_preview_exists === false;
  const missingLabel = remoteDevice
    ? tr("state.fileMissingFrom").replace("{device}", remoteDevice)
    : tr("state.fileMissing");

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

  const startEdit = () => {
    setDraft(entry.content);
    setEditing(true);
  };

  const saveEdit = async () => {
    const text = draft.trim();
    if (!text) return;
    await api.updateContent(entry.id, text);
    setEditing(false);
    onChanged();
  };

  const saveImage = async () => {
    const ext = (() => {
      const m = /\.([a-zA-Z0-9]+)$/.exec(entry.content);
      return m ? m[1].toLowerCase() : "png";
    })();
    const path = await save({
      filters: [
        { name: "Images", extensions: ["png", "jpg", "jpeg", "webp", "gif"] },
      ],
      defaultPath: `clipboard-${entry.id}.${ext}`,
    });
    if (typeof path !== "string" || !path) return;
    try {
      await api.saveEntryImage(entry.id, path);
    } catch {
      /* 保存失败静默 */
    }
  };

  const pullFromPeer = async () => {
    setPulling(true);
    try {
      await api.lanPullFile(entry.id);
      onChanged();
    } catch {
      /* 拉取失败：保留缺失态，稍后可重试 */
    } finally {
      setPulling(false);
    }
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
          {tr(I18N_TYPE_KEYS[entry.content_type] ?? "filter.type.text")}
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
        {remoteDevice && (
          <span className="entry-device" title={remoteDevice}>
            {remoteDevice}
          </span>
        )}
        <span className="entry-time">{formatRelative(entry.timestamp, lang)}</span>
        <button className="icon-btn" onClick={onClose}>
          <X size={17} />
        </button>
      </div>

      <div className="detail-pane__content">
        {editing ? (
          <div className="detail-edit">
            <textarea
              rows={8}
              value={draft}
              onChange={(e) => setDraft(e.target.value)}
              onCompositionStart={onCompositionStart}
              onCompositionEnd={onCompositionEnd}
              placeholder={tr("entry.textPlaceholder")}
            />
            <div className="detail-edit__actions">
              <button className="btn" onClick={saveEdit}>
                <PenLine size={15} /> {tr("detail.save")}
              </button>
              <button className="btn" onClick={() => setEditing(false)}>
                {tr("detail.cancel")}
              </button>
            </div>
          </div>
        ) : hidden ? (
          <div className="detail-sensitive">
            <EyeOff size={20} />
            <span>{tr("state.hiddenSensitive")}</span>
          </div>
        ) : imgSrc ? (
          <>
            <img className="detail-image" src={imgSrc} alt={tr("state.imgAlt")} />
            {ocrText && (
              <div className="detail-ocr">
                <div className="detail-ocr__title">
                  <AlignLeft size={14} /> {tr("detail.ocrText")}
                  <button
                    className="detail-ocr__copy"
                    onClick={() => void api.copyText(ocrText)}
                  >
                    {tr("action.copy")}
                  </button>
                </div>
                <pre className="detail-ocr__body">{ocrText}</pre>
              </div>
            )}
          </>
        ) : entry.content_type === "video" && videoThumb ? (
          <img
            className="detail-image"
            src={convertFileSrc(videoThumb)}
            alt={tr("state.imgAlt")}
          />
        ) : filePaths.length > 0 ? (
          <>
            <ul className="file-list">
              {filePaths.map((p, i) => (
                <li className="file-list__item" key={i} title={p}>
                  <span className="file-list__name">{baseName(p)}</span>
                  {!fileMissing && (
                    <>
                      <span className="file-list__path">{p}</span>
                      <button
                        className="file-list__copy"
                        onClick={() => void api.copyText(p)}
                      >
                        {tr("action.copyPath")}
                      </button>
                    </>
                  )}
                </li>
              ))}
              {fileMissing && (
                <li className="file-list__missing">{missingLabel}</li>
              )}
            </ul>
            {textPreview && (
              <pre className="text-file-preview">
                {textPreview.content}
                {textPreview.truncated && (
                  <span className="text-file-preview__truncated">
                    {"…"}
                  </span>
                )}
              </pre>
            )}
          </>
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
            <TagIcon size={14} /> {tr("view.tags")}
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
              placeholder={tr("detail.addTagPlaceholder")}
              value={tagInput}
              onChange={(e) => setTagInput(e.target.value)}
              onCompositionStart={onCompositionStart}
              onCompositionEnd={onCompositionEnd}
              onKeyDown={(e) => {
                if (isComposing(e)) return;
                if (e.key === "Enter") addTag();
              }}
            />
          </div>
        </div>

        <div className="detail-pane__section">
          <div className="detail-pane__section-title">
            <StickyNote size={14} /> {tr("detail.note")}
          </div>
          <textarea
            rows={3}
            placeholder={tr("detail.notePlaceholder")}
            value={note}
            onChange={(e) => setNote(e.target.value)}
            onCompositionStart={onCompositionStart}
            onCompositionEnd={onCompositionEnd}
            onBlur={() => {
              if (!composingRef.current) saveNote();
            }}
          />
        </div>
      </div>

      <div className="detail-pane__footer">
        <div className="detail-pane__footer-group">
          {sensitive && (
            <button
              className="btn"
              title={revealed ? tr("state.toggleRevealOff") : tr("state.toggleRevealOn")}
              onClick={() => setRevealed((v) => !v)}
            >
              {revealed ? <EyeOff size={15} /> : <Eye size={15} />}
              {revealed ? tr("state.hide") : tr("state.reveal")}
            </button>
          )}
          <button className="btn" onClick={() => copyEntry(false)}>
            <Copy size={15} /> {tr("action.copy")}
          </button>
          <button
            className="btn"
            title={tr("detail.plainTitle")}
            onClick={() => copyEntry(true)}
          >
            <AlignLeft size={15} /> {tr("action.copyPlain")}
          </button>
          {canEdit && !editing && (
            <button className="btn" onClick={startEdit}>
              <PenLine size={15} /> {tr("detail.edit")}
            </button>
          )}
          <button
            className="btn"
            title={tr("detail.externalTitle")}
            onClick={() => api.openExternal(entry.id)}
          >
            <ExternalLink size={15} /> {tr("action.externalOpen")}
          </button>
          {entry.content_type === "image" && (
            <button className="btn" onClick={saveImage}>
              <Download size={15} /> {tr("action.saveAs")}
            </button>
          )}
          {fileMissing && (
            <button className="btn" onClick={pullFromPeer} disabled={pulling}>
              <Download size={15} />{" "}
              {pulling ? tr("state.pulling") : tr("action.pullFromPeer")}
            </button>
          )}
        </div>
        <div className="detail-pane__footer-group detail-pane__footer-group--meta">
          <button
            className={`btn ${entry.is_pinned ? "active" : ""}`}
            onClick={() => api.togglePin(entry.id).then(onChanged)}
          >
            <Pin size={15} /> {entry.is_pinned ? tr("action.unpin") : tr("action.pin")}
          </button>
          <button
            className={`btn ${entry.is_favorite ? "active" : ""}`}
            onClick={() => api.toggleFavorite(entry.id).then(onChanged)}
          >
            <Star size={15} /> {entry.is_favorite ? tr("action.unfavorite") : tr("action.favorite")}
          </button>
        </div>
        <div className="detail-pane__footer-group detail-pane__footer-group--danger">
          <button className="btn btn--danger" onClick={() => onDelete(entry.id)}>
            <Trash2 size={15} /> {tr("action.delete")}
          </button>
        </div>
      </div>
    </aside>
  );
}
