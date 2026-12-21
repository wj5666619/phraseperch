import {
  Pin,
  Star,
  Copy,
  Trash2,
  FileText,
  Link as LinkIcon,
  Image as ImageIcon,
  File,
  Code2,
  Film,
  PenLine,
  ListPlus,
  Check,
  GripVertical,
  KeyRound,
} from "lucide-react";
import { useEffect, useState } from "react";
import type { ClipboardEntry } from "../../shared/types";
import { formatRelative, TYPE_META } from "../../shared/format";
import { tagStyle } from "../../shared/tagColor";
import { hasSensitiveTag } from "../../shared/sensitive";
import { convertFileSrc } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { api } from "../../shared/ipc";
import { getVideoThumb } from "../../shared/videoThumb";
import {
  setupDragDataTransfer,
  nativeDragPayload,
  createDragGhostBadge,
} from "../../shared/dragDrop";
import { useT, useLang } from "../../shared/i18n";

const I18N_TYPE_KEYS: Record<string, string> = {
  text: "filter.type.text",
  link: "filter.type.link",
  image: "filter.type.image",
  file: "filter.type.file",
  code: "filter.type.code",
  video: "filter.type.video",
  rich_text: "filter.type.richText",
};

const ICONS: Record<string, typeof FileText> = {
  text: FileText,
  link: LinkIcon,
  image: ImageIcon,
  file: File,
  code: Code2,
  video: Film,
  rich_text: PenLine,
  otp: KeyRound,
};

interface Props {
  index: number;
  entry: ClipboardEntry;
  active: boolean;
  selected: boolean;
  checked: boolean;
  queued: boolean;
  showType: boolean;
  showTime: boolean;
  showTags: boolean;
  showThumbnail: boolean;
  tagSize: number;
  showSourceIcon: boolean;
  actionsSelectedOnly: boolean;
  myDeviceId?: string;
  keepPanelOpen: boolean;
  onSelect: (entry: ClipboardEntry) => void;
  onToggleSelect: (id: number) => void;
  onTogglePin: (id: number) => void;
  onToggleFavorite: (id: number) => void;
  onCopy: (entry: ClipboardEntry, plain: boolean) => void;
  onDelete: (id: number) => void;
  onQueue: (entry: ClipboardEntry) => void;
  onContextMenuEntry: (e: React.MouseEvent, entry: ClipboardEntry) => void;
  onPinDragStart: (e: React.DragEvent, id: number) => void;
  onPinDrop: (e: React.DragEvent, id: number) => void;
}

export default function EntryCard({
  index,
  entry,
  active,
  selected,
  checked,
  queued,
  showType,
  showTime,
  showTags,
  showThumbnail,
  tagSize,
  showSourceIcon,
  actionsSelectedOnly,
  myDeviceId,
  keepPanelOpen,
  onSelect,
  onToggleSelect,
  onTogglePin,
  onToggleFavorite,
  onCopy,
  onDelete,
  onQueue,
  onContextMenuEntry,
  onPinDragStart,
  onPinDrop,
}: Props) {
  const Icon = ICONS[entry.content_type] ?? FileText;
  const tr = useT();
  const lang = useLang();
  const meta = TYPE_META[entry.content_type] ?? TYPE_META.text;
  const sensitive = hasSensitiveTag(entry.tags);
  const sourceInitial = entry.source_app.trim().charAt(0).toUpperCase();
  // 跨端条目：设备标识与本机不同且带来设备名时，展示对端来源设备
  const remoteDevice =
    entry.device_id && entry.device_id !== myDeviceId && entry.device_name
      ? entry.device_name
      : "";
  const imgSrc =
    entry.content_type === "image" && showThumbnail
      ? convertFileSrc(entry.thumbnail || entry.content)
      : null;
  const filePaths =
    entry.content_type === "file" || entry.content_type === "video"
      ? entry.content.split("\n").filter(Boolean)
      : [];
  const [videoThumb, setVideoThumb] = useState<string | null>(null);
  // 拖拽中占位态：保持原卡片尺寸不跳动，半透明提示落点，避免列表内顺序错乱。
  const [dragging, setDragging] = useState(false);

  useEffect(() => {
    if (entry.content_type !== "video" || !showThumbnail) return;
    const first = filePaths[0];
    if (!first) return;
    let cancelled = false;
    void getVideoThumb(first).then((src) => {
      if (!cancelled) setVideoThumb(src);
    });
    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [entry.content_type, showThumbnail, filePaths[0]]);
  const videoName =
    entry.content_type === "video" && filePaths[0]
      ? filePaths[0].split(/[\\/]/).pop() ?? filePaths[0]
      : "";
  const baseName = (p: string) => p.split(/[\\/]/).pop() ?? p;
  // 跨端并入的 file/video：路径在本机不存在时降级为缺失态，不再铺长绝对路径。
  const fileMissing =
    (entry.content_type === "file" || entry.content_type === "video") &&
    entry.file_preview_exists === false;
  const missingLabel = remoteDevice
    ? tr("state.fileMissingFrom").replace("{device}", remoteDevice)
    : tr("state.fileMissing");

  return (
    <div
      data-index={index}
      draggable
      className={`entry-card fade-up ${active ? "active" : ""} ${
        selected ? "selected" : ""
      } ${checked ? "checked" : ""} ${dragging ? "dragging" : ""} ${
        entry.is_pinned ? "pinned" : ""
      }`}
      onClick={() => onSelect(entry)}
      onContextMenu={(e) => onContextMenuEntry(e, entry)}
      onDragEnd={() => setDragging(false)}
      onDragStart={(e) => {
        setDragging(true);
        // 置顶条目：从手柄起拖走内部重排，不触发系统 OLE 拖出窗。
        if (
          entry.is_pinned &&
          (e.target as HTMLElement).closest(".entry-card__grip")
        ) {
          e.dataTransfer.setData("text/x-pp-pin", String(entry.id));
          e.dataTransfer.effectAllowed = "move";
          onPinDragStart(e, entry.id);
          return;
        }
        const payload = nativeDragPayload(entry, filePaths);
        if (payload) {
          // 中止 WebView2 自带拖拽，改由后端起系统 OLE 拖拽源。
          e.preventDefault();
          const scale = window.devicePixelRatio || 1;
          let badge: HTMLCanvasElement;
          try {
            badge = createDragGhostBadge(entry, filePaths, "", scale);
          } catch {
            badge = createDragGhostBadge(entry, filePaths, "", 1);
          }
          const request = {
            files: payload.files,
            text: payload.text,
            html: payload.html,
            url: payload.url,
            preview: badge.toDataURL("image/png").split(",")[1] ?? "",
            previewWidth: parseFloat(badge.style.width),
            previewHeight: parseFloat(badge.style.height),
            grabX: 24,
            grabY: 20,
            scale,
          };
          void (async () => {
            const unlisten = await listen<{ accepted: boolean; inside: boolean }>(
              "native-drag-ended",
              (event) => {
                unlisten();
                const { accepted, inside } = event.payload;
                if (accepted && !inside && !keepPanelOpen) void api.hideMainWindow();
              }
            );
            try {
              await api.startNativeDrag(request);
            } catch (err) {
              unlisten();
              console.error(err);
            }
          })();
          return;
        }
        setupDragDataTransfer(e.dataTransfer, entry, filePaths);
        e.dataTransfer.setData("application/x-phraseperch-id", String(entry.id));
      }}
    >
      <div className="entry-card__head">
        {entry.is_pinned && (
          <span className="entry-card__grip" title={tr("action.pinReorder")}>
            <GripVertical size={15} />
          </span>
        )}
        {showType && (
          <span className="entry-type" style={{ color: meta.color }}>
            {entry.file_icon ? (
              <img
                className="entry-type__img"
                src={convertFileSrc(entry.file_icon)}
                alt=""
                loading="lazy"
              />
            ) : (
              <Icon size={15} />
            )}
            {tr(I18N_TYPE_KEYS[entry.content_type] ?? "filter.type.text")}
          </span>
        )}
        {entry.source_app && showSourceIcon && (
          <span className="entry-source" title={entry.source_app}>
            {entry.app_icon ? (
              <img
                className="source-avatar source-avatar--img"
                src={convertFileSrc(entry.app_icon)}
                alt=""
                loading="lazy"
              />
            ) : (
              <span className="source-avatar">{sourceInitial}</span>
            )}
            {entry.source_app}
          </span>
        )}
        {remoteDevice && (
          <span className="entry-device" title={remoteDevice}>
            {remoteDevice}
          </span>
        )}
        {sensitive && <span className="sensitive-chip">sensitive</span>}
        {showTime && (
          <span className="entry-time">{formatRelative(entry.timestamp, lang)}</span>
        )}
        <div
          className={`entry-actions${actionsSelectedOnly ? " entry-actions--selected-only" : ""}`}
          onClick={(e) => e.stopPropagation()}
        >
          <button
            className={`entry-check${checked ? " on" : ""}`}
            title={tr("action.select")}
            onClick={(e) => {
              e.stopPropagation();
              onToggleSelect(entry.id);
            }}
          >
            {checked && <Check size={13} />}
          </button>
          <button
            className={`icon-btn ${entry.is_pinned ? "active" : ""}`}
            title={tr("action.pin")}
            onClick={() => onTogglePin(entry.id)}
          >
            <Pin size={16} />
          </button>
          <button
            className={`icon-btn ${entry.is_favorite ? "active" : ""}`}
            title={tr("action.favorite")}
            onClick={() => onToggleFavorite(entry.id)}
          >
            <Star size={16} />
          </button>
          <button
            className={`icon-btn ${queued ? "active" : ""}`}
            title={queued ? tr("state.queueTipAdded") : tr("state.queueTipAdd")}
            onClick={() => onQueue(entry)}
          >
            {queued ? <Check size={16} /> : <ListPlus size={16} />}
          </button>
          <button
            className="icon-btn"
            title={tr("detail.plainTitle")}
            onClick={(e) => onCopy(entry, e.shiftKey)}
          >
            <Copy size={16} />
          </button>
          <button
            className="icon-btn"
            title={tr("action.delete")}
            onClick={() => onDelete(entry.id)}
          >
            <Trash2 size={16} />
          </button>
        </div>
      </div>
      <div className="entry-card__preview">
        {imgSrc ? (
          <span className="entry-thumb-wrap">
            <img className="entry-thumb" src={imgSrc} alt={tr("state.imgAlt")} loading="lazy" />
            <span className="entry-thumb__name" title={entry.content}>
              {baseName(entry.content)}
            </span>
          </span>
        ) : entry.content_type === "video" ? (
          videoThumb ? (
            <img
              className="entry-thumb video-thumb__img"
              src={convertFileSrc(videoThumb)}
              alt=""
              loading="lazy"
              title={filePaths[0]}
            />
          ) : (
            <span className="video-thumb" title={filePaths[0]}>
              <Film size={26} />
              <span className="video-thumb__name">{videoName}</span>
              {fileMissing && <span className="file-missing-badge">{missingLabel}</span>}
            </span>
          )
        ) : filePaths.length > 0 ? (
          <span className="file-preview">
            {filePaths.slice(0, 3).map((p, i) => (
              <span className="file-preview__path" key={i} title={p}>
                <span className="file-preview__name">{baseName(p)}</span>
                {!fileMissing && <span className="file-preview__dir">{p}</span>}
              </span>
            ))}
            {filePaths.length > 3 && (
              <span className="file-preview__more">
                +{filePaths.length - 3}
              </span>
            )}
            {fileMissing && <span className="file-missing-badge">{missingLabel}</span>}
            {filePaths.length === 1 && (
              <button
                className="file-preview__copy"
                title={tr("action.copyPath")}
                onClick={(e) => {
                  e.stopPropagation();
                  void api.copyText(filePaths[0]);
                }}
              >
                <Copy size={12} />
              </button>
            )}
          </span>
        ) : (
          entry.preview
        )}
      </div>
      {showTags && entry.tags.length > 0 && (
        <div className="entry-card__tags" data-tag-size={tagSize}>
          {entry.tags.map((t) => (
            <span className="tag-chip" key={t} style={tagStyle(t)}>
              {t}
            </span>
          ))}
        </div>
      )}
    </div>
  );
}
