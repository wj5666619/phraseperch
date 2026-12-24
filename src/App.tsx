import { useEffect, useMemo, useRef, useState } from "react";
import {
  ListX,
  Send,
  X,
  Copy,
  AlignLeft,
  Pin,
  Star,
  ListPlus,
  ExternalLink,
  Trash2,
  ArrowUp,
  ArrowDown,
  StickyNote,
  FolderOpen,
  ClipboardPaste,
  Download,
} from "lucide-react";
import { listen } from "@tauri-apps/api/event";
import { convertFileSrc } from "@tauri-apps/api/core";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { Virtuoso, type VirtuosoHandle } from "react-virtuoso";
import {
  getCurrentWindow,
  currentMonitor,
  primaryMonitor,
  availableMonitors,
  cursorPosition,
  LogicalSize,
  LogicalPosition,
} from "@tauri-apps/api/window";
import Header, { type ViewMode } from "./features/header/Header";
import EntryCard from "./features/list/EntryCard";
import DetailPane from "./features/detail/DetailPane";
import Drawer, { type DrawerPanel } from "./features/drawer/Drawer";
import { useEntries } from "./shared/useEntries";
import { api } from "./shared/ipc";
import { inDateRange, dateRangeBounds } from "./shared/format";
import { parseQuery } from "./shared/searchQuery";
import type { ListParams } from "./shared/ipc";
import { setTagOverrides } from "./shared/tagColor";
import { playTick, bindAudioWarmup } from "./shared/sound";
import { accentVars } from "./shared/utils/palette";
import ContextMenu, { type MenuItem } from "./shared/components/ContextMenu";
import ConfirmDialog from "./shared/components/ConfirmDialog";
import TextInputDialog from "./shared/components/TextInputDialog";
import AnnouncementTicker from "./shared/components/AnnouncementTicker";
import { useAnnouncements } from "./shared/announcement";
import type { ClipboardEntry, Settings } from "./shared/types";
import { I18nProvider, normalizeLang, useT, type Lang } from "./shared/i18n";

const DOCK_WIDTH = 12;
const NORMAL_W = 920;
const NORMAL_H = 640;
const MIN_W = 360;
const MIN_H = 260;
const RESIZE_GAP = 6;
const RESUME_DELAY = 1200;

type GroupRow =
  | { kind: "section"; key: string; title: string }
  | { kind: "entry"; filteredIndex: number; entry: ClipboardEntry };

const win = getCurrentWindow();

type ResizeDir =
  | "East"
  | "North"
  | "NorthEast"
  | "NorthWest"
  | "South"
  | "SouthEast"
  | "SouthWest"
  | "West";

const RESIZE_HANDLES: { dir: ResizeDir; cls: string }[] = [
  { dir: "NorthWest", cls: "rs-nw" },
  { dir: "North", cls: "rs-n" },
  { dir: "NorthEast", cls: "rs-ne" },
  { dir: "West", cls: "rs-w" },
  { dir: "East", cls: "rs-e" },
  { dir: "SouthWest", cls: "rs-sw" },
  { dir: "South", cls: "rs-s" },
  { dir: "SouthEast", cls: "rs-se" },
];

function MainApp({ onLangChange }: { onLangChange?: (lang: Lang) => void }) {
  const {
    entries,
    loading,
    reload,
    togglePin,
    toggleFavorite,
    removeEntry,
    remove,
  } = useEntries();

  const [search, setSearch] = useState("");
  // 搜索词防抖：停顿后再触发后端检索，避免每次按键全量拉取
  const [debouncedQuery, setDebouncedQuery] = useState("");
  const [view, setView] = useState<ViewMode>("all");
  const [typeFilter, setTypeFilter] = useState("");
  const [activeTag, setActiveTag] = useState("");
  const [dateRange, setDateRange] = useState("");
  const [sourceApp, setSourceApp] = useState("");
  const [selected, setSelected] = useState<ClipboardEntry | null>(null);
  const [selectedIds, setSelectedIds] = useState<Set<number>>(new Set());
  const [drawer, setDrawer] = useState<DrawerPanel>(null);
  const [addOpen, setAddOpen] = useState(false);
  const [toast, setToast] = useState("");
  const [menu, setMenu] = useState<{
    entry: ClipboardEntry;
    x: number;
    y: number;
  } | null>(null);
  const [confirm, setConfirm] = useState<{
    title: string;
    message?: string;
    confirmText: string;
    danger: boolean;
    action: () => void;
  } | null>(null);
  const [showScrollTop, setShowScrollTop] = useState(false);
  // 分组标题吸顶：Virtuoso 的行是绝对定位，CSS sticky 无效，改用浮层标签跟随当前可见段
  const [stickySection, setStickySection] = useState<{ key: string; title: string } | null>(
    null
  );

  const [activeIndex, setActiveIndex] = useState(-1);
  const [queue, setQueue] = useState<ClipboardEntry[]>([]);
  const [detailWidth, setDetailWidth] = useState(320);
  // 主体可用宽度：窄窗时详情栏改为覆盖式抽屉，避免把列表压成细条。
  // 判定同时看"窗口够不够窄"和"扣掉详情栏后列表还剩多少"——详情栏被拖到 480 时也要让位。
  // 列表最小 420：再窄卡片正文每行只剩十来个字、标题和来源行开始互相挤，观感比单栏差。
  const bodyRef = useRef<HTMLDivElement | null>(null);
  const [bodyWidth, setBodyWidth] = useState(0);
  // 详情栏实际宽度：用户拖拽值之上再按窗口比例收一下，宽窗不至于一直卡在 320、窄窗又能让位。
  const effectiveDetailWidth =
    bodyWidth > 0
      ? Math.min(detailWidth, Math.max(280, Math.round(bodyWidth * 0.38)))
      : detailWidth;
  const narrow =
    bodyWidth > 0 && (bodyWidth < 620 || bodyWidth - effectiveDetailWidth < 480);
  const [settings, setSettings] = useState<Settings | null>(null);
  const settingsRef = useRef<Settings | null>(null);
  const announcementsEnabled = settings?.announcements_enabled ?? true;
  const {
    announcements,
    history,
    dismiss: dismissAnnouncement,
    restore: restoreAnnouncement,
  } = useAnnouncements(announcementsEnabled);
  const t = useT();
  const [docked, setDocked] = useState(false);
  const dockedRef = useRef(false);
  const dockTimer = useRef<number | null>(null);
  // 停靠前保存的正常窗口几何（逻辑坐标）：恢复时据此还原尺寸与位置，避免回弹默认大小 / 居中
  const normalGeoRef = useRef<{ x: number; y: number; w: number; h: number } | null>(null);
  // 当前正常窗口几何（逻辑坐标），用于持久化与停靠呼出还原
  const geometryRef = useRef<{ x: number; y: number; w: number; h: number } | null>(null);
  const geoSaveTimer = useRef<number | null>(null);
  const toastTimer = useRef<number | null>(null);
  const listRef = useRef<VirtuosoHandle>(null);
  // 置顶条目内部拖拽重排：记录当前拖拽中的置顶条目 id。
  const dragPinId = useRef<number | null>(null);

  // 拖动详情栏分隔线调整宽度（260–480）；主列表宽度随剩余空间自适应
  const startResizeDetail = (e: React.MouseEvent) => {
    e.preventDefault();
    const startX = e.clientX;
    const startW = detailWidth;
    const onMove = (ev: MouseEvent) => {
      const next = Math.min(480, Math.max(260, startW - (ev.clientX - startX)));
      setDetailWidth(next);
    };
    const onUp = () => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
    };
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
  };

  // 双击边缘恢复默认详情栏宽度（主列表随之回到默认占比）
  const DEFAULT_DETAIL_WIDTH = 320;

  useEffect(() => {
    bindAudioWarmup();
  }, []);

  // 监听主体宽度：窗口拉窄/贴边窄条时自动切到单栏布局
  useEffect(() => {
    const el = bodyRef.current;
    if (!el) return;
    setBodyWidth(el.clientWidth);
    const ro = new ResizeObserver((entries) => {
      const w = entries[0]?.contentRect.width ?? 0;
      if (w > 0) setBodyWidth(w);
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  useEffect(() => {
    api.getSettings().then((s) => {
      setSettings(s);
      settingsRef.current = s;
      setTagOverrides(s.tag_colors);
      applyAppearance(s);
      onLangChange?.(normalizeLang(s.language));
      // 还原上次保存的窗口宽高位置（落在显示器内）
      if (s.window_geometry) {
        geometryRef.current = s.window_geometry;
        normalGeoRef.current = s.window_geometry;
        void applySavedGeometry(s.window_geometry);
      }
    });
  }, []);

  // 设置面板改动后回刷顶层 settings，保证提示音、边缘停靠、跟随鼠标等即时生效。
  const refreshSettings = async () => {
    try {
      const s = await api.getSettings();
      setSettings(s);
      settingsRef.current = s;
      setTagOverrides(s.tag_colors);
      applyAppearance(s);
      onLangChange?.(normalizeLang(s.language));
    } catch {
      /* 设置不可用时保持现状 */
    }
  };

  // 队列：启动拉取 + 监听后端热键触发后的队列变更
  useEffect(() => {
    api.queueList().then(setQueue);
    let unlistenQueue: (() => void) | undefined;
    let unlistenSearch: (() => void) | undefined;
    let unlistenSync: (() => void) | undefined;
    let unlistenAudio: (() => void) | undefined;
    listen<ClipboardEntry[]>("queue-changed", (e) => setQueue(e.payload)).then(
      (u) => {
        unlistenQueue = u;
      }
    );
    listen("focus-search", () => {
      const input = document.querySelector<HTMLInputElement>(".search-box input");
      // 校验搜索框存在且可见，聚焦并选中已有文本；不可见时回退到列表容器，避免焦点丢失
      if (input && input.offsetParent !== null) {
        input.focus();
        input.select();
      } else {
        document.querySelector<HTMLElement>(".entry-list")?.focus();
      }
    }).then((u) => {
      unlistenSearch = u;
    });
    listen<string>("sync-error", (e) => {
      showToast(e.payload);
    }).then((u) => {
      unlistenSync = u;
    });
    // 全局热键复制/粘贴成功后的提示音：直接用启动时读入、设置面板改动时同步的 settingsRef，
    // 不再每次粘贴都跨 IPC 取一份完整设置（粘贴是高频操作，这一跳能省掉一次序列化往返）
    listen<{ kind: "copy" | "paste" }>("audio-feedback", async (e) => {
      let s = settingsRef.current;
      if (!s) {
        try {
          s = await api.getSettings();
        } catch {
          /* 读取失败时按默认音量与开关发声 */
        }
      }
      const volume = s?.sound_volume ?? 0.12;
      if (e.payload.kind === "copy") {
        playTick(s?.sound_feedback ?? true, volume, 880);
      } else {
        playTick(s?.sound_paste ?? true, volume, 620);
      }
    }).then((u) => {
      unlistenAudio = u;
    });
    return () => {
      unlistenQueue?.();
      unlistenSearch?.();
      unlistenSync?.();
      unlistenAudio?.();
    };
  }, []);

  const applyAppearance = (s: Settings) => {
    const skin = s.theme || "sticky";
    document.body.dataset.skin = skin;
    const alpha = Math.min(1, Math.max(0.3, s.background_opacity || 0.72));
    document.body.dataset.alpha = String(alpha);
    document.body.style.setProperty("--bg-alpha", String(alpha));
    const imgAlpha = Math.min(1, Math.max(0, s.background_image_opacity ?? 0.5));
    document.body.style.setProperty("--bg-image-alpha", String(imgAlpha));
    document.body.dataset.border = s.show_app_border ? "1" : "0";
    const mode =
      s.color_mode === "auto"
        ? window.matchMedia("(prefers-color-scheme: dark)").matches
          ? "dark"
          : "light"
        : s.color_mode;
    document.body.dataset.theme = mode;
    document.body.dataset.compact = s.compact_mode ? "1" : "0";
    document.body.dataset.font = String(Math.min(2, Math.max(0, s.font_size)));
    document.body.dataset.split = s.split_view ? "1" : "0";
    const accent = accentVars(s.accent_palette);
    if (accent["--accent"]) {
      for (const [k, v] of Object.entries(accent)) {
        document.body.style.setProperty(k, v);
      }
    } else {
      document.body.style.removeProperty("--accent");
      document.body.style.removeProperty("--accent-rgb");
      document.body.style.removeProperty("--accent-2");
    }
    if (s.custom_background && s.custom_background.trim() !== "") {
      document.body.style.setProperty(
        "--bg-image",
        `url("${convertFileSrc(s.custom_background)}")`
      );
      document.body.dataset.bg = "image";
    } else {
      document.body.style.removeProperty("--bg-image");
      document.body.dataset.bg = "none";
    }
  };

  // 显示器解析：光标所在屏优先，失败回退主显示器 / 首个可用显示器，避免多屏下定位落空
  const resolveMonitor = async () => {
    return (
      (await currentMonitor()) ??
      (await primaryMonitor()) ??
      (await availableMonitors())[0] ??
      null
    );
  };

  // ===== 窗口几何：读取当前几何 / 应用保存几何 / 去抖持久化 =====
  const readCurrentGeo = async () => {
    try {
      const size = await win.outerSize();
      const pos = await win.outerPosition();
      const mon = await resolveMonitor();
      const scale = mon?.scaleFactor || 1;
      return {
        x: pos.x / scale,
        y: pos.y / scale,
        w: size.width / scale,
        h: size.height / scale,
      };
    } catch {
      return null;
    }
  };

  // 把保存的几何钳制到当前显示器内后应用到窗口
  const applySavedGeometry = async (g: { x: number; y: number; w: number; h: number }) => {
    const mon = await resolveMonitor();
    const scale = mon?.scaleFactor || 1;
    const mw = mon ? mon.size.width / scale : NORMAL_W;
    const mh = mon ? mon.size.height / scale : NORMAL_H;
    const mx = mon ? mon.position.x / scale : 0;
    const my = mon ? mon.position.y / scale : 0;
    const w = Math.min(Math.max(g.w, MIN_W), Math.max(MIN_W, mw - 10));
    const h = Math.min(Math.max(g.h, MIN_H), Math.max(MIN_H, mh - 10));
    const tx = Math.min(Math.max(g.x, mx + 5), Math.max(mx + 5, mx + mw - w - 5));
    const ty = Math.min(Math.max(g.y, my + 5), Math.max(my + 5, my + mh - h - 5));
    await win.setSize(new LogicalSize(w, h));
    await win.setPosition(new LogicalPosition(tx, ty));
  };

  // 去抖把当前几何写入设置持久化；同时同步到停靠还原引用
  const persistGeometry = async () => {
    const geo = await readCurrentGeo();
    if (!geo) return;
    geometryRef.current = geo;
    normalGeoRef.current = geo;
    if (geoSaveTimer.current) window.clearTimeout(geoSaveTimer.current);
    geoSaveTimer.current = window.setTimeout(async () => {
      const cur = settingsRef.current;
      if (!cur) return;
      const next = { ...cur, window_geometry: geo };
      settingsRef.current = next;
      try {
        await api.saveSettings(next);
      } catch {
        /* 落盘失败仅保留内存几何 */
      }
    }, 400);
  };

  // ===== 边缘停靠：贴右缘收缩为窄条，鼠标靠近呼出，离开延迟收回 =====
  const dockToEdge = async () => {
    try {
      if (dockedRef.current) return; // 已停靠，避免重复收窄覆盖正常几何
      const mon = await resolveMonitor();
      if (!mon) return;
      const scale = mon.scaleFactor || 1;
      const mw = mon.size.width / scale;
      const mh = mon.size.height / scale;
      const mx = mon.position.x / scale;
      const my = mon.position.y / scale;
      // 收起窄条前保存当前正常窗口几何
      const geo = await readCurrentGeo();
      if (geo) {
        normalGeoRef.current = geo;
        geometryRef.current = geo;
      }
      // 提前标记停靠态：收窄过程触发的 resize / move 不参与持久化，避免记住窄条几何
      dockedRef.current = true;
      // 放宽最小尺寸约束，否则窄条会被 minWidth 钳制回正常宽度
      await win.setMinSize(new LogicalSize(DOCK_WIDTH, 120));
      await win.setSize(new LogicalSize(DOCK_WIDTH, mh));
      await win.setPosition(new LogicalPosition(mx + mw - DOCK_WIDTH, my));
      setDocked(true);
    } catch {
      /* 显示器信息不可用时保持现状 */
    }
  };

  // 从停靠窄条恢复：还原停靠前保存的尺寸与位置，贴回右缘，不居中、不回弹默认大小
  const restoreFromDock = async () => {
    try {
      const mon = await resolveMonitor();
      const scale = mon?.scaleFactor || 1;
      await win.setMinSize(new LogicalSize(MIN_W, MIN_H));

      const mw = mon ? mon.size.width / scale : NORMAL_W;
      const mh = mon ? mon.size.height / scale : NORMAL_H;
      const mx = mon ? mon.position.x / scale : 0;
      const my = mon ? mon.position.y / scale : 0;

      // 尺寸：优先还原停靠前保存的正常尺寸并钳制在最小尺寸与显示器范围内；
      // 无保存兜底才用默认尺寸，不再每次强制回弹默认大小。
      const saved = normalGeoRef.current;
      let w = saved ? saved.w : NORMAL_W;
      let h = saved ? saved.h : NORMAL_H;
      w = Math.min(Math.max(w, MIN_W), Math.max(MIN_W, mw - 10));
      h = Math.min(Math.max(h, MIN_H), Math.max(MIN_H, mh - 10));
      await win.setSize(new LogicalSize(w, h));

      // 位置：贴回停靠同侧（右缘），纵向保留停靠前位置；不再居中到屏幕中心。
      let tx = mx + mw - w - 5;
      let ty = saved ? saved.y : my + 5;
      if (tx < mx + 5) tx = mx + 5;
      if (ty < my + 5) ty = my + 5;
      if (ty + h > my + mh - 5) ty = my + mh - h - 5;
      await win.setPosition(new LogicalPosition(tx, ty));

      setDocked(false);
      dockedRef.current = false;
    } catch {
      /* ignore */
    }
  };

  // 仅把窗口位置约束在显示器内，不改动用户已调整的尺寸（普通聚焦唤起用）
  const ensureOnScreen = async () => {
    try {
      const mon = await resolveMonitor();
      if (!mon) return;
      const scale = mon.scaleFactor || 1;
      const mw = mon.size.width / scale;
      const mh = mon.size.height / scale;
      const mx = mon.position.x / scale;
      const my = mon.position.y / scale;
      const size = await win.outerSize();
      const pos = await win.outerPosition();
      const w = size.width / scale;
      const h = size.height / scale;
      let tx = pos.x / scale;
      let ty = pos.y / scale;
      if (tx < mx + 5) tx = mx + 5;
      if (tx + w > mx + mw - 5) tx = mx + mw - w - 5;
      if (ty < my + 5) ty = my + 5;
      if (ty + h > my + mh - 5) ty = my + mh - h - 5;
      await win.setPosition(new LogicalPosition(tx, ty));
    } catch {
      /* ignore */
    }
  };

  // 跟随鼠标：定位到光标下方居中，保留当前窗口尺寸
  const followMouse = async () => {
    try {
      const mon = await resolveMonitor();
      const cursorPhys = await cursorPosition();
      const scale = mon?.scaleFactor || 1;
      const mw = (mon?.size.width ?? NORMAL_W) / scale;
      const mh = (mon?.size.height ?? NORMAL_H) / scale;
      const mx = (mon?.position.x ?? 0) / scale;
      const my = (mon?.position.y ?? 0) / scale;
      const cursor = { x: cursorPhys.x / scale, y: cursorPhys.y / scale };
      const size = await win.outerSize();
      const w = size.width / scale;
      const h = size.height / scale;
      let tx = cursor.x - w / 2;
      let ty = cursor.y + 12;
      if (tx < mx + 5) tx = mx + 5;
      if (tx + w > mx + mw - 5) tx = mx + mw - w - 5;
      if (ty + h > my + mh) {
        const above = cursor.y - h - 12;
        ty = above >= my ? above : my + mh - h - 5;
      }
      if (ty < my + 5) ty = my + 5;
      await win.setMinSize(new LogicalSize(MIN_W, MIN_H));
      await win.setPosition(new LogicalPosition(tx, ty));
      setDocked(false);
      dockedRef.current = false;
    } catch {
      /* 光标或显示器不可用时保持现状 */
    }
  };

  const edgeDocking = settings?.edge_docking ?? false;
  const followMouseEnabled = settings?.follow_mouse ?? false;

  useEffect(() => {
    if (edgeDocking) {
      dockToEdge();
    } else if (followMouseEnabled) {
      followMouse();
    } else {
      // 非停靠 / 非跟随：只把窗口约束在显示器内，不强制覆盖用户已调整的尺寸
      ensureOnScreen();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [edgeDocking, followMouseEnabled]);

  // 窗口缩放 / 移动后去抖持久化几何（停靠窄条态不参与保存，避免把窄条几何记住）
  useEffect(() => {
    const offResized = win.onResized(() => {
      if (!dockedRef.current) void persistGeometry();
    });
    const offMoved = win.onMoved(() => {
      if (!dockedRef.current) void persistGeometry();
    });
    return () => {
      void offResized;
      void offMoved;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // 每次窗口聚焦唤起时按设置定位；非停靠态不重置用户已调整的窗口尺寸。
  useEffect(() => {
    const unlisten = win.onFocusChanged((focused) => {
      if (!focused) return;
      const s = settingsRef.current;
      if (!s) return;
      if (s.follow_mouse) {
        void followMouse();
      } else if (s.edge_docking) {
        // 贴边开启：主动唤起时若仍停在窄条则恢复完整窗口；正常停靠态保持不动
        if (dockedRef.current) void restoreFromDock();
      } else if (dockedRef.current) {
        void restoreFromDock();
      } else {
        void ensureOnScreen();
      }
    });
    return () => {
      void unlisten;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const handleDockEnter = () => {
    if (dockTimer.current) {
      window.clearTimeout(dockTimer.current);
      dockTimer.current = null;
    }
    if (edgeDocking && docked) restoreFromDock();
  };

  const handleDockLeave = () => {
    if (!edgeDocking) return;
    if (dockTimer.current) window.clearTimeout(dockTimer.current);
    dockTimer.current = window.setTimeout(() => dockToEdge(), RESUME_DELAY);
  };

  // 全窗拖拽：除交互控件与条目/详情/抽屉等内容区外，空白处按住即可移动窗口
  const DRAG_EXCLUDE =
    "button,input,select,textarea,a,[role='button']," +
    ".entry-card,.detail-pane,.detail-placeholder,.detail-resizer," +
    ".queue-bar,.batch-bar,.segmented,.type-filters,.search-box,.header-select," +
    ".context-menu,.confirm-dialog,.text-input-dialog,.drawer,.announcement-ticker," +
    ".resize-handle,.scroll-top,.section-title";
  const onShellMouseDown = (e: React.MouseEvent) => {
    if (e.button !== 0) return;
    const target = e.target as HTMLElement;
    if (target.closest(DRAG_EXCLUDE)) return;
    e.preventDefault();
    void win.startDragging();
  };

  const showToast = (msg: string) => {
    if (toastTimer.current) window.clearTimeout(toastTimer.current);
    setToast(msg);
    toastTimer.current = window.setTimeout(() => setToast(""), 1500);
  };

  const confirmAddEntry = async (text: string) => {
    await api.addManualEntry(text);
    setAddOpen(false);
    showToast(t("toast.entryAdded"));
    reload();
  };

  // 复制/粘贴后收起面板；开启「钉住面板」则保持驻留不收起。
  const maybeHidePanel = async () => {
    if (settings?.keep_panel_open) return;
    await api.hideMainWindow();
  };

  useEffect(() => {
    const handle = window.setTimeout(() => {
      setDebouncedQuery(search.trim());
    }, 150);
    return () => window.clearTimeout(handle);
  }, [search]);

  // 搜索框既能搜词也能写 `tag:工作 type:图片 app:chrome 近7天`：前缀优先于下拉，
  // 清空搜索框即撤销，不必再去同步两套筛选状态。
  const parsed = useMemo(() => parseQuery(search), [search]);
  const parsedDebounced = useMemo(() => parseQuery(debouncedQuery), [debouncedQuery]);
  const effType = parsed.type ?? typeFilter;
  const effApp = parsed.app ?? sourceApp;
  const effRange = parsed.range ?? dateRange;
  const effTag = parsed.tag || (view === "tags" ? activeTag : "");
  const query = parsed.words.join(" ");

  const sourceApps = useMemo(() => {
    const set = new Set<string>();
    entries.forEach((e) => {
      if (e.source_app) set.add(e.source_app);
    });
    return Array.from(set).sort();
  }, [entries]);

  const filtered = useMemo(
    () =>
      entries.filter((e) => {
        if (view === "favorites" && !e.is_favorite) return false;
        if (effTag && !e.tags.some((tag) => tag.includes(effTag))) return false;
        if (effType && e.content_type !== effType) return false;
        // 与后端一致：来源按子串、忽略大小写匹配。下拉给的是 chrome.exe，搜索框写 app:chrome 也该命中。
        if (effApp && !e.source_app.toLowerCase().includes(effApp.toLowerCase())) return false;
        if (!inDateRange(e.timestamp, effRange)) return false;
        if (query) {
          // 与后端一致：多词按空格拆开、全部命中才算命中；OCR 文本与预览也参与匹配，
          // 否则「搜截图里的字」会被这层兜底过滤掉。
          const words = query.split(/\s+/).filter(Boolean);
          const hit = words.every(
            (w) =>
              e.content.toLowerCase().includes(w) ||
              e.source_app.toLowerCase().includes(w) ||
              (e.preview || "").toLowerCase().includes(w) ||
              (e.ocr_text || "").toLowerCase().includes(w) ||
              e.tags.some((t) => t.toLowerCase().includes(w))
          );
          if (!hit) return false;
        }
        return true;
      }),
    [entries, view, effTag, effType, effApp, effRange, query]
  );

  // 分组分段视图：固定 → 今天 → 图片 → 链接 → 其他；条目携带 filtered 下标兼容键盘导航。
  const groupedRows = useMemo<GroupRow[]>(() => {
    const startOfToday = new Date(
      new Date().getFullYear(),
      new Date().getMonth(),
      new Date().getDate()
    ).getTime();
    const pinned: number[] = [];
    const today: number[] = [];
    const images: number[] = [];
    const links: number[] = [];
    const others: number[] = [];
    filtered.forEach((e, i) => {
      if (e.is_pinned) {
        pinned.push(i);
      } else if (e.timestamp >= startOfToday) {
        today.push(i);
      } else if (e.content_type === "image") {
        images.push(i);
      } else if (e.content_type === "link") {
        links.push(i);
      } else {
        others.push(i);
      }
    });
    const rows: GroupRow[] = [];
    const pushSection = (key: string, title: string, idxs: number[]) => {
      if (!idxs.length) return;
      rows.push({ kind: "section", key, title });
      idxs.forEach((i) => rows.push({ kind: "entry", filteredIndex: i, entry: filtered[i] }));
    };
    pushSection("pinned", t("view.pinned"), pinned);
    pushSection("today", t("filter.time.today"), today);
    pushSection("image", t("filter.type.image"), images);
    pushSection("link", t("filter.type.link"), links);
    pushSection("other", t("group.other"), others);
    return rows;
  }, [filtered, t]);

  // 筛选是可以叠加的（视图 / 标签 / 类型 / 时间 / 来源 / 搜索），叠起来后经常忘了是哪几层在生效。
  // 任一层不在默认值就亮出「清除筛选」入口，一键复位。
  const filtersActive =
    view !== "all" ||
    activeTag !== "" ||
    typeFilter !== "" ||
    dateRange !== "" ||
    sourceApp !== "" ||
    search.trim() !== "";

  const clearFilters = () => {
    setView("all");
    setActiveTag("");
    setTypeFilter("");
    setDateRange("");
    setSourceApp("");
    setSearch("");
    setActiveIndex(-1);
  };

  const queueIds = useMemo(() => new Set(queue.map((q) => q.id)), [queue]);

  // 筛选条件下推服务端检索（同时保留下方内存过滤作为兜底）
  const loadParams = useMemo<ListParams>(() => {
    const bounds = dateRangeBounds(parsedDebounced.range ?? dateRange);
    return {
      search: parsedDebounced.words.join(" ") || undefined,
      type_filter: (parsedDebounced.type ?? typeFilter) || undefined,
      tag:
        parsedDebounced.tag ||
        (view === "tags" ? activeTag || undefined : undefined) ||
        undefined,
      favorites_only: view === "favorites" ? true : undefined,
      source_app: (parsedDebounced.app ?? sourceApp) || undefined,
      start_ts: bounds.start ?? undefined,
      end_ts: bounds.end ?? undefined,
    };
  }, [parsedDebounced, typeFilter, view, activeTag, sourceApp, dateRange]);

  useEffect(() => {
    reload(loadParams);
  }, [reload, loadParams]);

  const handleSelect = async (entry: ClipboardEntry) => {
    if (settings?.click_copy_only) {
      const plain = settings.click_paste_mode === "left_plain";
      handleCopy(entry, plain);
      return;
    }
    setSelected(entry);
    setActiveIndex(filtered.findIndex((x) => x.id === entry.id));
    // 列表条目未携带富文本快照，选中后按 id 拉全量补全详情展示。
    try {
      const full = await api.getEntry(entry.id);
      if (full) setSelected(full);
    } catch {
      /* 保留已选条目 */
    }
  };

  const handleCopy = async (entry: ClipboardEntry, plain = false) => {
    await api.copyToClipboard(entry.id, plain);
    playTick(settings?.sound_feedback ?? true, settings?.sound_volume ?? 0.12);
    showToast(plain ? t("toast.copiedPlain") : t("toast.copied"));
    reload();
    await maybeHidePanel();
  };

  const handlePaste = async (entry: ClipboardEntry, plain = false) => {
    // 提示音由后端在隐藏面板前发出的 audio-feedback 事件触发（见 App 监听）。
    await api.pasteEntry(entry.id, plain);
    showToast(t("toast.pasted"));
    reload();
    await maybeHidePanel();
  };

  const handleLanSendFile = async (entry: ClipboardEntry) => {
    try {
      await api.lanSendFile(entry.id);
      showToast(t("toast.lanSentFile"));
    } catch (e) {
      showToast(String(e));
    }
  };

  const doDelete = async (id: number) => {
    await removeEntry(id);
    setQueue((q) => q.filter((x) => x.id !== id));
    // 删除的正是当前详情条目时清空面板，避免残留已删内容盖住下层。
    if (selected?.id === id) setSelected(null);
    setSelectedIds((prev) => {
      const next = new Set(prev);
      next.delete(id);
      return next;
    });
  };

  const requestDelete = (entry: ClipboardEntry) => {
    setConfirm({
      title: t("confirm.deleteTitle"),
      message: entry.preview,
      confirmText: t("action.delete"),
      danger: true,
      action: () => doDelete(entry.id),
    });
  };

  const toggleSelect = (id: number) => {
    setSelectedIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const selectAllFiltered = () => {
    setSelectedIds(new Set(filtered.map((e) => e.id)));
  };

  const clearSelection = () => setSelectedIds(new Set());

  const doBatchDelete = async () => {
    const ids = [...selectedIds];
    if (ids.length === 0) return;
    await api.deleteEntries(ids);
    ids.forEach((id) => remove(id));
    setQueue((q) => q.filter((x) => !ids.includes(x.id)));
    if (selected && ids.includes(selected.id)) setSelected(null);
    setSelectedIds(new Set());
  };

  const requestBatchDelete = () => {
    setConfirm({
      title: t("confirm.batchDeleteTitle"),
      message: t("confirm.batchDeleteMsg").replace("{n}", String(selectedIds.size)),
      confirmText: t("action.delete"),
      danger: true,
      action: doBatchDelete,
    });
  };

  const requestClearHistory = () => {
    setConfirm({
      title: t("confirm.clearHistoryTitle"),
      message: t("confirm.clearHistoryMsg"),
      confirmText: t("action.delete"),
      danger: true,
      action: async () => {
        await api.clearHistory(true);
        setQueue([]);
        setSelected(null);
        setSelectedIds(new Set());
        reload();
      },
    });
  };

  const doBatchSave = async () => {
    const dir = await openDialog({ directory: true });
    if (typeof dir !== "string" || !dir) return;
    const ids = [...selectedIds].sort((a, b) => a - b);
    const n = await api.saveEntriesBatch(ids, dir);
    showToast(t("toast.savedBatch").replace("{n}", String(n)));
  };

  /// 选中条目导出：按扩展名决定格式（.md / .txt / .csv），只读不改库。
  const doBatchExport = async () => {
    const ids = [...selectedIds].sort((a, b) => a - b);
    if (!ids.length) return;
    const path = await saveDialog({
      filters: [
        { name: "Markdown", extensions: ["md"] },
        { name: "纯文本", extensions: ["txt"] },
        { name: "CSV", extensions: ["csv"] },
      ],
      defaultPath: "phraseperch-selection.md",
    });
    if (typeof path !== "string" || !path) return;
    const lower = path.toLowerCase();
    const format = lower.endsWith(".txt") ? "txt" : lower.endsWith(".csv") ? "csv" : "md";
    try {
      const n = await api.exportEntriesToFile(ids, format, path);
      showToast(t("toast.exported").replace("{n}", String(n)));
    } catch (e) {
      showToast(String(e));
    }
  };

  const enqueue = async (entry: ClipboardEntry) => {
    if (queueIds.has(entry.id)) {
      await api.queueRemove(entry.id);
    } else {
      await api.queueAdd(entry.id);
    }
    const q = await api.queueList();
    setQueue(q);
  };

  const removeFromQueue = async (id: number) => {
    await api.queueRemove(id);
    setQueue((q) => q.filter((x) => x.id !== id));
  };

  /// 置顶条目上移/下移：与相邻置顶条目交换 pinned_order 后刷新。
  const movePinned = async (id: number, dir: -1 | 1) => {
    const pinned = entries
      .filter((e) => e.is_pinned)
      .sort((a, b) => (b.pinned_order ?? 0) - (a.pinned_order ?? 0));
    const idx = pinned.findIndex((e) => e.id === id);
    const swapIdx = idx + dir;
    if (idx < 0 || swapIdx < 0 || swapIdx >= pinned.length) return;
    const a = pinned[idx];
    const b = pinned[swapIdx];
    await api.updatePinnedOrder([
      [a.id, b.pinned_order ?? 0],
      [b.id, a.pinned_order ?? 0],
    ]);
    reload();
  };

  /// 置顶条目拖拽重排：按新顺序重新分配 pinned_order（大者靠前）后批量写回。
  const reorderPinned = async (dragId: number, targetId: number) => {
    if (dragId === targetId) return;
    const pinned = entries
      .filter((e) => e.is_pinned)
      .sort((a, b) => (b.pinned_order ?? 0) - (a.pinned_order ?? 0));
    const from = pinned.findIndex((e) => e.id === dragId);
    const to = pinned.findIndex((e) => e.id === targetId);
    if (from < 0 || to < 0) return;
    const next = [...pinned];
    const [moved] = next.splice(from, 1);
    next.splice(to, 0, moved);
    const n = next.length;
    const orders: [number, number][] = next.map((e, i) => [e.id, n - i]);
    await api.updatePinnedOrder(orders);
    reload();
  };

  const requestClearQueue = () => {
    setConfirm({
      title: t("confirm.clearQueueTitle"),
      message: t("confirm.clearQueueMsg").replace("{n}", String(queue.length)),
      confirmText: t("common.clear"),
      danger: true,
      action: async () => {
        await api.queueClear();
        setQueue([]);
      },
    });
  };

  const copyQueueInOrder = async () => {
    if (queue.length === 0) return;
    let count = 0;
    while (true) {
      const next = await api.queuePasteNext(false);
      if (!next) break;
      count++;
      await new Promise((r) => setTimeout(r, 220));
    }
    showToast(
      count > 0
        ? t("toast.pastedCount").replace("{n}", String(count))
        : t("toast.queueEmpty")
    );
    // 逐条粘贴提示音由 paste_next_inner 内部事件触发，这里不再重复发声。
    setQueue([]);
    reload();
    await maybeHidePanel();
  };

  const buildMenu = (entry: ClipboardEntry): MenuItem[] => {
    const menu: MenuItem[] = [
      {
        key: "copy",
        label: t("action.copy"),
        icon: <Copy size={14} />,
        onClick: () => handleCopy(entry),
      },
      {
        key: "plain",
        label: t("action.copyPlain"),
        icon: <AlignLeft size={14} />,
        onClick: () => handleCopy(entry, true),
      },
      {
        key: "paste",
        label: t("action.paste"),
        icon: <ClipboardPaste size={14} />,
        onClick: () => handlePaste(entry),
      },
      {
        key: "pin",
        label: entry.is_pinned ? t("action.unpin") : t("action.pin"),
        icon: <Pin size={14} />,
        active: entry.is_pinned,
        onClick: () => togglePin(entry.id),
      },
    ];
    if (entry.is_pinned) {
      menu.push(
        {
          key: "pin-up",
          label: t("action.pinUp"),
          icon: <ArrowUp size={14} />,
          onClick: () => movePinned(entry.id, -1),
        },
        {
          key: "pin-down",
          label: t("action.pinDown"),
          icon: <ArrowDown size={14} />,
          onClick: () => movePinned(entry.id, 1),
        }
      );
    }
    menu.push(
      {
        key: "fav",
        label: entry.is_favorite ? t("action.unfavorite") : t("action.favorite"),
        icon: <Star size={14} />,
        active: entry.is_favorite,
        onClick: () => toggleFavorite(entry.id),
      },
      {
        key: "queue",
        label: queueIds.has(entry.id) ? t("action.removeQueue") : t("action.addQueue"),
        icon: <ListPlus size={14} />,
        onClick: () => enqueue(entry),
      },
      {
        key: "external",
        label: t("action.externalOpen"),
        icon: <ExternalLink size={14} />,
        onClick: () => api.openExternal(entry.id),
      },
      ...(entry.content_type === "image" ||
      entry.content_type === "file" ||
      entry.content_type === "video"
        ? [
            {
              key: "lan-send",
              label: t("action.lanSendFile"),
              icon: <Send size={14} />,
              onClick: () => handleLanSendFile(entry),
            },
          ]
        : []),
      ...(entry.content_type === "file" || entry.content_type === "video"
        ? [
            {
              key: "reveal",
              label: t("action.reveal"),
              icon: <FolderOpen size={14} />,
              onClick: () => api.revealFile(entry.id),
            },
          ]
        : []),
      ...(entry.content_type === "image"
        ? [
            {
              key: "sticker",
              label: t("action.sticker"),
              icon: <StickyNote size={14} />,
              onClick: () => api.openSticker(entry.id),
            },
          ]
        : []),
      { key: "div1", label: "", divider: true, onClick: () => {} },
      {
        key: "del",
        label: t("action.delete"),
        icon: <Trash2 size={14} />,
        danger: true,
        onClick: () => requestDelete(entry),
      }
    );
    return menu;
  };

  const scrollTop = () => listRef.current?.scrollToIndex({ index: 0, align: "start" });

  // 过滤结果变化时校正高亮下标；列表清空时焦点回到 -1。
  useEffect(() => {
    if (filtered.length === 0) {
      if (activeIndex !== -1) setActiveIndex(-1);
    } else if (activeIndex >= filtered.length) {
      setActiveIndex(filtered.length - 1);
    }
  }, [filtered.length, activeIndex]);

  // 高亮条目滚动到可视区域（虚拟化列表用 scrollToIndex）
  useEffect(() => {
    if (activeIndex < 0) return;
    listRef.current?.scrollToIndex({ index: activeIndex, align: "center" });
  }, [activeIndex]);

  // 键盘导航：↑↓ 移动焦点，Enter 复制，Shift+Enter 纯文本复制，Delete 删除
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (drawer) return;
      const el = e.target as HTMLElement | null;
      const tag = el?.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA" || el?.isContentEditable) return;

      const len = filtered.length;
      if (len === 0) return;

      // 数字键 1–9 快速粘贴对应条目（独立于方向键开关；需配合修饰键）
      const modifier = settings?.quick_paste_modifier ?? "alt";
      const modifierMatch =
        modifier === "disabled"
          ? false
          : modifier === "ctrl"
            ? e.ctrlKey
            : modifier === "alt"
              ? e.altKey
              : modifier === "shift"
                ? e.shiftKey
                : e.metaKey;
      if (
        settings?.number_paste &&
        modifierMatch &&
        /^[1-9]$/.test(e.key)
      ) {
        const entry = filtered[Number(e.key) - 1];
        if (entry) {
          e.preventDefault();
          handleCopy(entry, false);
        }
        return;
      }

      if (!(settings?.arrow_key_selection ?? true)) return;

      if (e.key === "ArrowDown") {
        e.preventDefault();
        setActiveIndex((i) => Math.min(Math.max(i, 0) + 1, len - 1));
      } else if (e.key === "ArrowUp") {
        e.preventDefault();
        setActiveIndex((i) => Math.max(i - 1, 0));
      } else if (e.key === "Enter") {
        e.preventDefault();
        const idx = activeIndex >= 0 ? activeIndex : 0;
        const entry = filtered[idx];
        if (entry) handleCopy(entry, e.shiftKey);
      } else if (e.key === "Delete" || e.key === "Backspace") {
        if (activeIndex < 0) return;
        const entry = filtered[activeIndex];
        if (!entry) return;
        e.preventDefault();
        doDelete(entry.id);
        // 删除后焦点回退到同位置，越界时夹到末位；列表清空则置回 -1。
        setActiveIndex(Math.max(-1, Math.min(activeIndex, len - 2)));
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  const handleSelectTag = (tag: string) => {
    setActiveTag(tag);
    setView("tags");
    setDrawer(null);
  };

  const openDrawer = (p: Exclude<DrawerPanel, null>) =>
    setDrawer((cur) => (cur === p ? null : p));

  return (
    <div
      className={`app-shell${docked ? " docked" : ""}${narrow ? " narrow" : ""}`}
      onMouseEnter={handleDockEnter}
      onMouseLeave={handleDockLeave}
      onMouseDown={onShellMouseDown}
    >
      {RESIZE_HANDLES.map((h) => (
        <div
          key={h.dir}
          className={`resize-handle ${h.cls}`}
          onMouseDown={(e) => {
            e.preventDefault();
            void win.startResizeDragging(h.dir);
          }}
        />
      ))}
      <div className="shell-scrim" aria-hidden="true" />
      <Header
        narrow={narrow}
        search={search}
        onSearch={setSearch}
        view={view}
        onViewChange={(v) => {
          setView(v);
          if (v !== "tags") setActiveTag("");
        }}
        typeFilter={typeFilter}
        onTypeFilter={setTypeFilter}
        dateRange={dateRange}
        onDateRange={setDateRange}
        sourceApp={sourceApp}
        onSourceApp={setSourceApp}
        sourceApps={sourceApps}
        filtersActive={filtersActive}
        onClearFilters={clearFilters}
        showSearch={settings?.show_search ?? true}
        showTagManager={settings?.tag_manager_enabled ?? true}
        onOpenSticker={() => openDrawer("sticker")}
        onOpenSettings={() => openDrawer("settings")}
        onOpenTags={() => openDrawer("tags")}
        onOpenInsights={() => openDrawer("insights")}
        onAddEntry={() => setAddOpen(true)}
        onClearHistory={requestClearHistory}
        onHideWindow={() => {
          // 隐藏前先脱离停靠窄条、恢复正常几何，避免再次显示时残留窄条
          void (async () => {
            await restoreFromDock();
            await api.hideMainWindow();
          })();
        }}
      />

      <div className={`app-body${narrow ? " app-body--narrow" : ""}`} ref={bodyRef}>
        <main
          className={`entry-list${selectedIds.size > 0 ? " multi-active" : ""}`}
          tabIndex={0}
        >
          {selectedIds.size > 0 && (
            <div className="batch-bar">
              <span className="batch-bar__count">
                {t("batch.selected").replace("{n}", String(selectedIds.size))}
              </span>
              <div className="batch-bar__actions">
                <button className="btn" onClick={selectAllFiltered}>
                  {t("batch.selectAll")}
                </button>
                <button className="btn" onClick={doBatchSave}>
                  <FolderOpen size={15} /> {t("batch.saveSelected")}
                </button>
                <button className="btn" onClick={doBatchExport}>
                  <Download size={15} /> {t("batch.exportSelected")}
                </button>
                <button className="btn" onClick={clearSelection}>
                  {t("action.cancel")}
                </button>
                <button className="btn btn--danger" onClick={requestBatchDelete}>
                  <Trash2 size={15} /> {t("batch.deleteSelected")}
                </button>
              </div>
            </div>
          )}
          {showScrollTop && (settings?.show_scroll_top_button ?? true) && (
            <button className="scroll-top" title={t("state.backToTop")} onClick={scrollTop}>
              <ArrowUp size={16} />
            </button>
          )}
          {/* 分组吸顶标签：滚到段中间也能看出当前在哪一组 */}
          {stickySection && (
            <div className="section-sticky" aria-hidden="true">
              {stickySection.title}
            </div>
          )}
          {loading && entries.length === 0 ? (
            <div className="panel-empty">{t("state.loading")}</div>
          ) : filtered.length === 0 ? (
            <div className="panel-empty">
              <div className="panel-empty__icon">🪶</div>
              <p>{t("state.emptyMatch")}</p>
            </div>
          ) : (
            <Virtuoso
              ref={listRef}
              data={groupedRows}
              overscan={6}
              increaseViewportBy={{ top: 240, bottom: 480 }}
              computeItemKey={(_, row) =>
                row.kind === "section" ? `sec-${row.key}` : `entry-${row.entry.id}`
              }
              atTopStateChange={(atTop) => setShowScrollTop(!atTop)}
              rangeChanged={(range) => {
                // 从首个可见行往前找最近的段标题；找不到说明还没滚到任何一段
                let i = range.startIndex;
                while (i >= 0 && groupedRows[i]?.kind !== "section") i -= 1;
                if (i < 0) {
                  setStickySection((prev) => (prev === null ? prev : null));
                  return;
                }
                const sec = groupedRows[i];
                if (sec.kind !== "section") return;
                // 段标题自己还整行贴顶时不叠浮层，免得两层标题重影
                const next =
                  i === range.startIndex ? null : { key: sec.key, title: sec.title };
                setStickySection((prev) => (prev?.key === next?.key ? prev : next));
              }}
              itemContent={(_, row) => {
                if (row.kind === "section") {
                  return (
                    <div className="section-title" key={row.key}>
                      {row.title}
                    </div>
                  );
                }
                const entry = row.entry;
                const idx = row.filteredIndex;
                return (
                  <div
                    style={{ marginBottom: 10 }}
                    onDragOver={(e) => {
                      if (!entry.is_pinned) return;
                      e.preventDefault();
                      e.dataTransfer.dropEffect = "move";
                    }}
                    onDrop={(e) => {
                      if (!entry.is_pinned) return;
                      e.preventDefault();
                      if (dragPinId.current !== null) {
                        void reorderPinned(dragPinId.current, entry.id);
                      }
                      dragPinId.current = null;
                    }}
                  >
                    <EntryCard
                      index={idx}
                      entry={entry}
                      active={activeIndex === idx}
                      selected={selected?.id === entry.id}
                      checked={selectedIds.has(entry.id)}
                      queued={queueIds.has(entry.id)}
                      showType={settings?.show_type ?? true}
                      showTime={settings?.show_time ?? true}
                      showTags={settings?.show_tags ?? true}
                      showThumbnail={settings?.show_thumbnail ?? true}
                      tagSize={settings?.tag_size ?? 1}
                      showSourceIcon={settings?.show_source_app_icon ?? true}
                      actionsSelectedOnly={settings?.hide_unselected_actions ?? false}
                      myDeviceId={settings?.device_id}
                      keepPanelOpen={settings?.keep_panel_open ?? false}
                      onSelect={handleSelect}
                      onTogglePin={togglePin}
                      onToggleFavorite={toggleFavorite}
                      onCopy={handleCopy}
                      onDelete={(id) => {
                        const target = filtered.find((x) => x.id === id);
                        if (target) requestDelete(target);
                      }}
                      onQueue={enqueue}
                      onToggleSelect={() => toggleSelect(entry.id)}
                      onContextMenuEntry={(e, entry) => {
                        e.preventDefault();
                        setMenu({ entry, x: e.clientX, y: e.clientY });
                      }}
                      onPinDragStart={(_, id) => {
                        dragPinId.current = id;
                      }}
                      onPinDrop={() => {
                        dragPinId.current = null;
                      }}
                    />
                  </div>
                );
              }}
            />
          )}
        </main>

        {settings?.split_view !== false && !narrow && (
          <aside className="detail-split" style={{ width: effectiveDetailWidth }}>
            <div
              className="detail-resizer"
              onMouseDown={startResizeDetail}
              onDoubleClick={() => setDetailWidth(DEFAULT_DETAIL_WIDTH)}
              title={t("state.resetWidth")}
            />
            {selected ? (
              <DetailPane
                entry={selected}
                onClose={() => setSelected(null)}
                onChanged={reload}
                onDelete={(id) => {
                  const target = entries.find((x) => x.id === id);
                  if (target) requestDelete(target);
                }}
              />
            ) : (
              <div className="detail-placeholder">
                <div className="panel-empty__icon">🗂️</div>
                <p>{t("state.emptyDetail")}</p>
              </div>
            )}
          </aside>
        )}

        {/* 窄窗单栏：详情浮在列表之上，可关闭返回列表，不再与列表抢宽度 */}
        {settings?.split_view !== false && narrow && selected && (
          <div className="detail-sheet" role="dialog" aria-modal="true">
            <DetailPane
              entry={selected}
              onClose={() => setSelected(null)}
              onChanged={reload}
              onDelete={(id) => {
                const target = entries.find((x) => x.id === id);
                if (target) requestDelete(target);
              }}
            />
          </div>
        )}
      </div>

      <AnnouncementTicker
        announcements={announcements}
        history={history}
        onDismiss={dismissAnnouncement}
        onRestore={restoreAnnouncement}
      />

      {queue.length > 0 && (
        <div className="queue-bar">
          <div className="queue-bar__head">
            <span className="queue-bar__title">
              <ListX size={15} /> {t("state.queue")}
              <em>{queue.length}</em>
            </span>
            <div className="queue-bar__actions">
              <button className="btn" onClick={copyQueueInOrder}>
                <Send size={14} /> {t("state.pasteInOrder")}
              </button>
              <button className="btn btn--danger" onClick={requestClearQueue}>
                <ListX size={14} /> {t("common.clear")}
              </button>
            </div>
          </div>
          <div className="queue-bar__list">
            {queue.map((item, i) => (
              <span className="queue-chip" key={item.id}>
                <b>{i + 1}</b>
                <span className="queue-chip__text">{item.preview}</span>
                <button onClick={() => removeFromQueue(item.id)}>
                  <X size={12} />
                </button>
              </span>
            ))}
          </div>
        </div>
      )}

      <Drawer
        panel={drawer}
        entries={entries}
        activeTag={activeTag}
        onSelectTag={handleSelectTag}
        onChanged={() => {
          reload();
          void refreshSettings();
        }}
        onClose={() => setDrawer(null)}
        onInsightFilter={(patch) => {
          // 洞察里点一行 = 把列表筛过去并收起抽屉，省掉再回头部找下拉
          if (patch.type) setTypeFilter(patch.type);
          if (patch.app) setSourceApp(patch.app);
          setActiveIndex(-1);
          setDrawer(null);
        }}
      />

      {menu && (
        <ContextMenu
          x={menu.x}
          y={menu.y}
          items={buildMenu(menu.entry)}
          onClose={() => setMenu(null)}
        />
      )}

      <ConfirmDialog
        open={confirm !== null}
        title={confirm?.title ?? ""}
        message={confirm?.message}
        confirmText={confirm?.confirmText ?? t("action.confirm")}
        danger={confirm?.danger ?? false}
        onConfirm={() => {
          confirm?.action();
          setConfirm(null);
        }}
        onCancel={() => setConfirm(null)}
      />

      <TextInputDialog
        open={addOpen}
        title={t("action.addEntry")}
        placeholder={t("entry.textPlaceholder")}
        confirmText={t("action.add")}
        onConfirm={confirmAddEntry}
        onCancel={() => setAddOpen(false)}
      />

      {toast && <div className="toast">{toast}</div>}
    </div>
  );
}

export default function App() {
  const [lang, setLang] = useState<Lang>("zh");
  useEffect(() => {
    api
      .getSettings()
      .then((s) => setLang(normalizeLang(s.language)))
      .catch(() => setLang("zh"));
  }, []);
  return (
    <I18nProvider lang={lang}>
      <MainApp onLangChange={setLang} />
    </I18nProvider>
  );
}
