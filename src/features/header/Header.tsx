import { useEffect, useRef, useState } from "react";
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
  Trash2,
  X,
  StickyNote,
  Clipboard,
  ChartNoAxesColumn,
  History,
  SlidersHorizontal,
} from "lucide-react";
import { useT } from "../../shared/i18n";
import { api } from "../../shared/ipc";
import {
  loadSearchHistory,
  pushSearchHistory,
  clearSearchHistory,
} from "../../shared/searchHistory";

export type ViewMode = "all" | "favorites" | "tags";

interface Props {
  /** 窄窗：时间/来源两个下拉收进「筛选」浮层，头部少占一行 */
  narrow: boolean;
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
  /** 任一层筛选（视图/标签/类型/时间/来源/搜索）非默认时为 true */
  filtersActive: boolean;
  onClearFilters: () => void;
  showSearch: boolean;
  showTagManager: boolean;
  onOpenSticker: () => void;
  onOpenSettings: () => void;
  onOpenTags: () => void;
  onOpenInsights: () => void;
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
  { value: "otp", key: "filter.type.otp" },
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
  narrow,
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
  filtersActive,
  onClearFilters,
  showSearch,
  showTagManager,
  onOpenSticker,
  onOpenSettings,
  onOpenTags,
  onOpenInsights,
  onAddEntry,
  onClearHistory,
  onHideWindow,
}: Props) {
  const t = useT();
  const [pinned, setPinned] = useState(false);

  // 最近查询：只在输入框聚焦时弹出，回车记一条，点一条直接填回搜索框。
  const [history, setHistory] = useState<string[]>(() => loadSearchHistory());
  const [historyOpen, setHistoryOpen] = useState(false);
  const searchBoxRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!historyOpen) return;
    const onDown = (e: MouseEvent) => {
      if (!searchBoxRef.current?.contains(e.target as Node)) setHistoryOpen(false);
    };
    document.addEventListener("mousedown", onDown);
    return () => document.removeEventListener("mousedown", onDown);
  }, [historyOpen]);

  const commitSearch = (value: string) => {
    const v = value.trim();
    if (!v) return;
    setHistory((cur) => pushSearchHistory(v, cur));
    setHistoryOpen(false);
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

  // 窄窗的「筛选」浮层：时间与来源两个下拉收进来，省掉一整行头部高度。
  // 点浮层外部或按 Esc 关闭，选中下拉后保持打开（可连续调整再关）。
  const [filterOpen, setFilterOpen] = useState(false);
  const filterPopRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!filterOpen) return;
    const onDown = (e: MouseEvent) => {
      if (!filterPopRef.current?.contains(e.target as Node)) setFilterOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setFilterOpen(false);
    };
    document.addEventListener("mousedown", onDown);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onDown);
      document.removeEventListener("keydown", onKey);
    };
  }, [filterOpen]);
  // 浮层收起了下拉，用圆点提示「时间/来源里有非默认值」
  const filterDot = Boolean(dateRange || sourceApp);

  // 类型筛选条在窄窗会横向溢出：溢出时两侧加渐隐，提示「还能往这滑」
  const filtersRef = useRef<HTMLDivElement>(null);
  const [filterFade, setFilterFade] = useState({ left: false, right: false });

  useEffect(() => {
    const el = filtersRef.current;
    if (!el) return;
    const sync = () => {
      const max = el.scrollWidth - el.clientWidth;
      setFilterFade({
        left: el.scrollLeft > 4,
        right: max > 4 && el.scrollLeft < max - 4,
      });
    };
    sync();
    el.addEventListener("scroll", sync, { passive: true });
    const ro = new ResizeObserver(sync);
    ro.observe(el);
    return () => {
      el.removeEventListener("scroll", sync);
      ro.disconnect();
    };
  }, []);

  const dateSelect = (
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
  );
  const sourceSelect =
    sourceApps.length > 0 ? (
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
    ) : null;

  return (
    <header className="app-header">
      <div className="app-header__row">
        <div className="brand" onDoubleClick={toggleMaximize}>
          <span className="brand__mark"><Clipboard size={20} /></span>
          <div className="brand__text">
            <strong>{t("app.name")}</strong>
            <span>{t("app.subtitle")}</span>
          </div>
        </div>
        {showSearch && (
          <div className="search-box" ref={searchBoxRef}>
            <Search size={16} />
            <input
              type="search"
              placeholder={t("common.searchPlaceholder")}
              value={search}
              onChange={(e) => onSearch(e.target.value)}
              onFocus={() => setHistoryOpen(true)}
              onKeyDown={(e) => {
                if (e.key === "Enter") commitSearch(search);
                if (e.key === "Escape") setHistoryOpen(false);
              }}
            />
            {historyOpen && (!search.trim() || history.length > 0) && (
              <div className="search-pop">
                {history.length > 0 && (
                  <>
                    <div className="search-pop__head">
                      <span>{t("search.recent")}</span>
                      <button
                        onMouseDown={(e) => e.preventDefault()}
                        onClick={() => setHistory(clearSearchHistory())}
                      >
                        {t("search.clearHistory")}
                      </button>
                    </div>
                    {history.map((h) => (
                      <button
                        className="search-pop__item"
                        key={h}
                        onMouseDown={(e) => e.preventDefault()}
                        onClick={() => {
                          onSearch(h);
                          setHistoryOpen(false);
                        }}
                      >
                        <History size={13} />
                        <span>{h}</span>
                      </button>
                    ))}
                  </>
                )}
                <div className="search-pop__syntax">{t("search.syntaxHint")}</div>
              </div>
            )}
          </div>
        )}
        <div className="app-header__actions">
          <div className="actions-group">
            <button className="icon-btn" title={t("action.addEntry")} onClick={onAddEntry}>
              <Plus size={18} />
            </button>
            <button className="icon-btn" title={t("drawer.tags")} onClick={onOpenTags}>
              <Tag size={18} />
            </button>
            <button className="icon-btn" title={t("drawer.sticker")} onClick={onOpenSticker}>
              <StickyNote size={18} />
            </button>
            <button className="icon-btn" title={t("drawer.insights")} onClick={onOpenInsights}>
              <ChartNoAxesColumn size={18} />
            </button>
            <button className="icon-btn" title={t("action.clearHistory")} onClick={onClearHistory}>
              <Trash2 size={18} />
            </button>
          </div>
          <span className="actions-divider" aria-hidden="true" />
          <div className="actions-group">
            <button
              className={`icon-btn${pinned ? " active" : ""}`}
              title={pinned ? t("action.unpinWindow") : t("action.pinWindow")}
              aria-pressed={pinned}
              onClick={togglePinned}
            >
              {pinned ? <PinOff size={18} /> : <Pin size={18} />}
            </button>
            <button className="icon-btn" title={t("common.settings")} onClick={onOpenSettings}>
              <Settings size={18} />
            </button>
            <button className="icon-btn" title={t("action.hideWindow")} onClick={onHideWindow}>
              <X size={18} />
            </button>
          </div>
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
        {!narrow ? (
          <div className="header-filters">
            {dateSelect}
            {sourceSelect}
            {filtersActive && (
              <button
                className="btn btn--ghost header-clear"
                onClick={onClearFilters}
                title={t("filter.clear.desc")}
              >
                <X size={13} /> {t("filter.clear")}
              </button>
            )}
          </div>
        ) : (
          /* 窄窗：两个下拉收进浮层，头部从 3 行降到 2 行，给列表腾高度 */
          <div className="header-filters header-filters--compact" ref={filterPopRef}>
            <button
              className={`icon-btn filter-toggle${filterDot ? " active" : ""}`}
              title={t("filter.title")}
              aria-expanded={filterOpen}
              onClick={() => setFilterOpen((v) => !v)}
            >
              <SlidersHorizontal size={17} />
              {filterDot && <span className="filter-toggle__dot" aria-hidden="true" />}
            </button>
            {filterOpen && (
              <div className="filter-pop" role="dialog">
                <div className="filter-pop__label">{t("filter.time.title")}</div>
                {dateSelect}
                {sourceSelect && (
                  <>
                    <div className="filter-pop__label">{t("filter.source.title")}</div>
                    {sourceSelect}
                  </>
                )}
                {filtersActive && (
                  <button
                    className="btn btn--ghost header-clear"
                    onClick={() => {
                      onClearFilters();
                      setFilterOpen(false);
                    }}
                    title={t("filter.clear.desc")}
                  >
                    <X size={13} /> {t("filter.clear")}
                  </button>
                )}
              </div>
            )}
          </div>
        )}
      </div>
      <div className="app-header__row">
        <div
          ref={filtersRef}
          className={
            "type-filters" +
            (filterFade.left ? " fade-left" : "") +
            (filterFade.right ? " fade-right" : "")
          }
        >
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
      </div>
    </header>
  );
}
