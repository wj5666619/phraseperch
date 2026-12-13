import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  Search,
  Settings,
  Star,
  Clock,
  Tag,
  Pin,
  PinOff,
  Plus,
  Eye,
  Trash2,
  X,
  StickyNote,
  Clipboard,
} from "lucide-react";
import { useT } from "../../shared/i18n";
import { api } from "../../shared/ipc";

export type ViewMode = "all" | "favorites" | "tags";

interface Props {
  search: string;
  onSearch: (v: string) => void;
  view: ViewMode;
  onViewChange: (v: ViewMode) => void;
  typeFilter: string;
  onTypeFilter: (v: string) => void;
  dateRange: string;
  onDateRange: (v: string) => void;
  sourceApp: string;
  onSourceApp: (v: string) => void;
  sourceApps: string[];
  showSearch: boolean;
  showTagManager: boolean;
  onOpenSticker: () => void;
  onOpenPreview: () => void;
  onOpenSettings: () => void;
  onOpenTags: () => void;
  onAddEntry: () => void;
  onClearHistory: () => void;
  onHideWindow: () => void;
}

const TYPE_FILTERS = [
  { value: "", key: "filter.type.all" },
  { value: "text", key: "filter.type.text" },
  { value: "image", key: "filter.type.image" },
  { value: "file", key: "filter.type.file" },
  { value: "link", key: "filter.type.link" },
  { value: "code", key: "filter.type.code" },
  { value: "video", key: "filter.type.video" },
  { value: "rich_text", key: "filter.type.richText" },
];

const DATE_RANGES = [
  { value: "", key: "filter.time.all" },
  { value: "today", key: "filter.time.today" },
  { value: "yesterday", key: "filter.time.yesterday" },
  { value: "7d", key: "filter.time.7d" },
  { value: "30d", key: "filter.time.30d" },
];

export default function Header({
  search,
  onSearch,
  view,
  onViewChange,
  typeFilter,
  onTypeFilter,
  dateRange,
  onDateRange,
  sourceApp,
  onSourceApp,
  sourceApps,
  showSearch,
  showTagManager,
  onOpenSticker,
  onOpenPreview,
  onOpenSettings,
  onOpenTags,
  onAddEntry,
  onClearHistory,
  onHideWindow,
}: Props) {
  const t = useT();
  const [pinned, setPinned] = useState(false);

  const win = getCurrentWindow();

  // 标题栏手动拖拽：落在按钮/输入框等可交互控件上时不触发，避免拦截点击
  const onDragStart = (e: React.MouseEvent) => {
    const target = e.target as HTMLElement;
    if (target.closest("button,input,select,textarea,a,[role='button']")) return;
    e.preventDefault();
    void win.startDragging();
  };

  useEffect(() => {
    api.getWindowPinned().then(setPinned).catch(() => {});
  }, []);

  const togglePinned = async () => {
    const next = !pinned;
    setPinned(next);
    try {
      await api.setWindowPinned(next);
    } catch {
      setPinned(!next);
    }
  };

  const toggleMaximize = () => {
    getCurrentWindow().toggleMaximize().catch(() => {});
  };
  return (
    <header className="app-header">
      <div className="app-header__row" onMouseDown={onDragStart}>
        <div className="brand" onDoubleClick={toggleMaximize}>
          <span className="brand__mark"><Clipboard size={20} /></span>
          <div className="brand__text">
            <strong>{t("app.name")}</strong>
            <span>{t("app.subtitle")}</span>
          </div>
        </div>
        {showSearch && (
          <div className="search-box">
            <Search size={16} />
            <input
              type="search"
              placeholder={t("common.searchPlaceholder")}
              value={search}
              onChange={(e) => onSearch(e.target.value)}
            />
          </div>
        )}
        <div className="app-header__actions">
          <button
            className={`icon-btn${pinned ? " active" : ""}`}
            title={pinned ? t("action.unpinWindow") : t("action.pinWindow")}
            aria-pressed={pinned}
            onClick={togglePinned}
          >
            {pinned ? <PinOff size={18} /> : <Pin size={18} />}
          </button>
          <button className="icon-btn" title={t("action.clearHistory")} onClick={onClearHistory}>
            <Trash2 size={18} />
          </button>
          <button className="icon-btn" title={t("drawer.tags")} onClick={onOpenTags}>
            <Tag size={18} />
          </button>
          <button className="icon-btn" title={t("action.addEntry")} onClick={onAddEntry}>
            <Plus size={18} />
          </button>
          <button className="icon-btn" title={t("drawer.sticker")} onClick={onOpenSticker}>
            <StickyNote size={18} />
          </button>
          <button className="icon-btn" title={t("preview.title")} onClick={onOpenPreview}>
            <Eye size={18} />
          </button>
          <button className="icon-btn" title={t("common.settings")} onClick={onOpenSettings}>
            <Settings size={18} />
          </button>
          <button className="icon-btn" title={t("action.hideWindow")} onClick={onHideWindow}>
            <X size={18} />
          </button>
        </div>
      </div>

      <div className="app-header__row app-header__row--sub">
        <div className="segmented">
          <button
            className={view === "all" ? "active" : ""}
            onClick={() => onViewChange("all")}
          >
            <Clock size={14} /> {t("view.all")}
          </button>
          <button
            className={view === "favorites" ? "active" : ""}
            onClick={() => onViewChange("favorites")}
          >
            <Star size={14} /> {t("view.favorites")}
          </button>
          {showTagManager && (
            <button
              className={view === "tags" ? "active" : ""}
              onClick={() => onViewChange("tags")}
            >
              <Tag size={14} /> {t("view.tags")}
            </button>
          )}
        </div>
        <div className="type-filters">
          {TYPE_FILTERS.map((f) => (
            <button
              key={f.value}
              className={typeFilter === f.value ? "active" : ""}
              onClick={() => onTypeFilter(f.value)}
            >
              {t(f.key)}
            </button>
          ))}
        </div>
        <div className="header-filters">
          <select
            className="header-select"
            value={dateRange}
            onChange={(e) => onDateRange(e.target.value)}
            title={t("filter.time.title")}
          >
            {DATE_RANGES.map((d) => (
              <option key={d.value} value={d.value}>
                {t(d.key)}
              </option>
            ))}
          </select>
          {sourceApps.length > 0 && (
            <select
              className="header-select"
              value={sourceApp}
              onChange={(e) => onSourceApp(e.target.value)}
              title={t("filter.source.title")}
            >
              <option value="">{t("filter.source.all")}</option>
              {sourceApps.map((a) => (
                <option key={a} value={a}>
                  {a}
                </option>
              ))}
            </select>
          )}
        </div>
      </div>
    </header>
  );
}
