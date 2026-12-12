import { Search, Smile, Settings, Star, Clock, Tag } from "lucide-react";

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
  onOpenEmoji: () => void;
  onOpenSettings: () => void;
}

const TYPE_FILTERS = [
  { value: "", label: "全部" },
  { value: "text", label: "文字" },
  { value: "image", label: "图片" },
  { value: "file", label: "文件" },
  { value: "link", label: "URL" },
  { value: "code", label: "代码" },
  { value: "video", label: "视频" },
  { value: "rich_text", label: "带格式" },
];

const DATE_RANGES = [
  { value: "", label: "全部时间" },
  { value: "today", label: "今天" },
  { value: "yesterday", label: "昨天" },
  { value: "7d", label: "近 7 天" },
  { value: "30d", label: "近 30 天" },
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
  onOpenEmoji,
  onOpenSettings,
}: Props) {
  return (
    <header className="app-header">
      <div className="app-header__row">
        <div className="brand">
          <span className="brand__mark">纳</span>
          <div className="brand__text">
            <strong>纳言</strong>
            <span>PhrasePerch</span>
          </div>
        </div>
        <div className="search-box">
          <Search size={16} />
          <input
            type="search"
            placeholder="搜索历史内容…"
            value={search}
            onChange={(e) => onSearch(e.target.value)}
          />
        </div>
        <div className="app-header__actions">
          <button className="icon-btn" title="表情库" onClick={onOpenEmoji}>
            <Smile size={18} />
          </button>
          <button className="icon-btn" title="设置" onClick={onOpenSettings}>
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
            <Clock size={14} /> 全部
          </button>
          <button
            className={view === "favorites" ? "active" : ""}
            onClick={() => onViewChange("favorites")}
          >
            <Star size={14} /> 收藏
          </button>
          <button
            className={view === "tags" ? "active" : ""}
            onClick={() => onViewChange("tags")}
          >
            <Tag size={14} /> 标签
          </button>
        </div>
        <div className="type-filters">
          {TYPE_FILTERS.map((t) => (
            <button
              key={t.value}
              className={typeFilter === t.value ? "active" : ""}
              onClick={() => onTypeFilter(t.value)}
            >
              {t.label}
            </button>
          ))}
        </div>
        <div className="header-filters">
          <select
            className="header-select"
            value={dateRange}
            onChange={(e) => onDateRange(e.target.value)}
            title="按时间筛选"
          >
            {DATE_RANGES.map((d) => (
              <option key={d.value} value={d.value}>
                {d.label}
              </option>
            ))}
          </select>
          {sourceApps.length > 0 && (
            <select
              className="header-select"
              value={sourceApp}
              onChange={(e) => onSourceApp(e.target.value)}
              title="按来源应用筛选"
            >
              <option value="">全部来源</option>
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
