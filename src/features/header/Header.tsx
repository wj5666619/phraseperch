import { Search, Settings, Star, Clock, Tag, Pin, Plus, Eye } from "lucide-react";
import { useT } from "../../shared/i18n";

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
  onAddEntry: () => void;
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
  onAddEntry,
}: Props) {
  const t = useT();
  return (
    <header className="app-header">
      <div className="app-header__row">
        <div className="brand">
          <span className="brand__mark">纳</span>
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
          <button className="icon-btn" title={t("action.addEntry")} onClick={onAddEntry}>
            <Plus size={18} />
          </button>
          <button className="icon-btn" title={t("drawer.sticker")} onClick={onOpenSticker}>
            <Pin size={18} />
          </button>
          <button className="icon-btn" title={t("preview.title")} onClick={onOpenPreview}>
            <Eye size={18} />
          </button>
          <button className="icon-btn" title={t("common.settings")} onClick={onOpenSettings}>
            <Settings size={18} />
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
