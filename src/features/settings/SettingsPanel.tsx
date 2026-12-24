import { createContext, useContext, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { X, Search, ImagePlus, Trash2, Plus, ChevronRight, File, Folder, Layers, MessageSquare } from "lucide-react";
import { open, save } from "@tauri-apps/plugin-dialog";
import { convertFileSrc } from "@tauri-apps/api/core";
import type { Settings, AppCleanupPolicy, UpdateStatus, ImportResult, BackupResult, EncStatus, LanStatus, LanMessage, DeviceInfo, LanPeer, AutostartStatus, ClipboardHistoryStatus, ThemePack } from "../../shared/types";
import { api } from "../../shared/ipc";
import { playTick } from "../../shared/sound";
import pkg from "../../../package.json";
import { useT, useLang } from "../../shared/i18n";
import { formatRelative } from "../../shared/format";
import { ConfigQrBlock } from "./ConfigQrBlock";
import { VERSION_HISTORY } from "../../shared/versionHistory";
import ConfirmDialog from "../../shared/components/ConfirmDialog";
import {
  PALETTES,
  accentVars,
  resolvePaletteColor,
  foregroundOn,
} from "../../shared/utils/palette";
import {
  buildLanQr,
  lanQrReady,
  qrText,
} from "../../shared/utils/configQr";
import {
  highlightParts,
  matchesQuery,
  normalizeQuery,
} from "../../shared/utils/settingsSearch";

/// 当前设置页的搜索词。空串表示未检索，此时分区按左侧导航切换。
const SettingsSearchCtx = createContext("");

/// 把命中词包成 <mark>，未命中部分原样输出。
function Highlight({ text }: { text: string }) {
  const query = useContext(SettingsSearchCtx);
  if (!query) return <>{text}</>;
  const parts = highlightParts(text, query);
  if (parts.length === 1 && !parts[0].hit) return <>{text}</>;
  return (
    <>
      {parts.map((part, i) =>
        part.hit ? <mark key={i}>{part.text}</mark> : <span key={i}>{part.text}</span>,
      )}
    </>
  );
}

function Row({
  label,
  desc,
  disabled,
  children,
}: {
  label: string;
  desc?: string;
  disabled?: boolean;
  children: React.ReactNode;
}) {
  const query = useContext(SettingsSearchCtx);
  // 检索态下不匹配的行直接不渲染，分组若整组不匹配由 CSS :has() 收起。
  if (!matchesQuery(label, desc, query)) return null;
  return (
    <div className={`settings-row${disabled ? " settings-row--disabled" : ""}`}>
      <div className="settings-row__text">
        <div className="settings-row__label">
          <Highlight text={label} />
        </div>
        {desc && (
          <div className="settings-row__desc">
            <Highlight text={desc} />
          </div>
        )}
      </div>
      {children}
    </div>
  );
}

function Group({
  title,
  hidden,
  children,
}: {
  title: string;
  hidden?: boolean;
  children: React.ReactNode;
}) {
  return (
    <div className={`settings-group${hidden ? " settings-group--hidden" : ""}`}>
      <div className="settings-group__title">{title}</div>
      {children}
    </div>
  );
}

type SectionGroup = "basic" | "clipboard" | "sync" | "data";

interface SectionMeta {
  key: string;
  titleKey: string;
  group: SectionGroup;
}

const SECTION_GROUPS: { key: SectionGroup; titleKey: string }[] = [
  { key: "basic", titleKey: "settings.nav.basic" },
  { key: "clipboard", titleKey: "settings.nav.clipboard" },
  { key: "sync", titleKey: "settings.nav.sync" },
  { key: "data", titleKey: "settings.nav.data" },
];

const SECTIONS: SectionMeta[] = [
  { key: "general", titleKey: "settings.group.general", group: "basic" },
  { key: "system", titleKey: "settings.group.system", group: "basic" },
  { key: "appearance", titleKey: "settings.group.appearance", group: "basic" },
  { key: "hotkey", titleKey: "settings.group.hotkey", group: "basic" },
  { key: "clipboard", titleKey: "settings.group.clipboard", group: "clipboard" },
  { key: "rules", titleKey: "settings.group.rules", group: "clipboard" },
  { key: "privacy", titleKey: "settings.group.privacy", group: "data" },
  { key: "lan", titleKey: "settings.group.lan", group: "sync" },
  { key: "security", titleKey: "settings.group.security", group: "data" },
  { key: "import", titleKey: "import.title", group: "data" },
  { key: "backup", titleKey: "backup.title", group: "data" },
  { key: "about", titleKey: "settings.group.about", group: "data" },
];

/// 版本记录的类别 -> CSS 后缀，方便按「新增 / 优化 / 修复」配色，不把中文塞进类名。
const VERSION_KIND_CLASS: Record<string, string> = {
  新增: "add",
  优化: "opt",
  修复: "fix",
  调整: "adj",
};

const LAN_MSG_ICON: Record<string, typeof MessageSquare> = {
  text: MessageSquare,
  file: File,
  folder: Folder,
  chunk: Layers,
};

const SKINS = [
  { value: "glass", labelKey: "settings.skin.glass" },
  { value: "paper", labelKey: "settings.skin.paper" },
  { value: "note", labelKey: "settings.skin.note" },
  { value: "retro", labelKey: "settings.skin.retro" },
  { value: "terminal", labelKey: "settings.skin.terminal" },
  { value: "ink", labelKey: "settings.skin.ink" },
  { value: "sakura", labelKey: "settings.skin.sakura" },
  { value: "receipt", labelKey: "settings.skin.receipt" },
  { value: "mica", labelKey: "settings.skin.mica" },
  { value: "acrylic", labelKey: "settings.skin.acrylic" },
  { value: "sticky", labelKey: "settings.skin.sticky" },
];

const HOTKEY_FIELDS = [  { key: "hotkey", labelKey: "settings.hk.hotkey" },
  { key: "sequential_hotkey", labelKey: "settings.hk.sequential" },
  { key: "plain_paste_hotkey", labelKey: "settings.hk.plain" },
  { key: "search_hotkey", labelKey: "settings.hk.search" },
  { key: "copy_only_hotkey", labelKey: "settings.hk.copyOnly" },
  { key: "quick_hotkey", labelKey: "settings.hk.quick" },
] as const;

const CONTENT_TYPES = [
  { value: "text", labelKey: "filter.type.text" },
  { value: "link", labelKey: "filter.type.link" },
  { value: "code", labelKey: "filter.type.code" },
  { value: "image", labelKey: "filter.type.image" },
  { value: "file", labelKey: "filter.type.file" },
  { value: "video", labelKey: "filter.type.video" },
  { value: "rich_text", labelKey: "filter.type.richText" },
] as const;

type HotkeyField = (typeof HOTKEY_FIELDS)[number]["key"];

const MODIFIER_KEYS = new Set(["Control", "Alt", "Shift", "Meta", "Os"]);

/// 序列化按键事件；null=纯修饰继续等待，""=无修饰被拒
function serializeHotkey(e: React.KeyboardEvent): string | null {
  if (MODIFIER_KEYS.has(e.key)) return null;
  const mods: string[] = [];
  if (e.ctrlKey) mods.push("Ctrl");
  if (e.altKey) mods.push("Alt");
  if (e.shiftKey) mods.push("Shift");
  if (e.metaKey) mods.push("Meta");
  if (mods.length === 0) return "";
  const main =
    e.key === " " ? "Space" : e.key.length === 1 ? e.key.toUpperCase() : e.key;
  return [...mods, main].join("+");
}

function HotkeyRecorder({
  value,
  recording,
  onStart,
  onCapture,
}: {
  value: string;
  recording: boolean;
  onStart: () => void;
  onCapture: (e: React.KeyboardEvent) => void;
}) {
  const rt = useT();
  return (
    <button
      type="button"
      className={`keycap recorder ${recording ? "recording" : ""}`}
      onClick={onStart}
      onKeyDown={onCapture}
      onBlur={onStart}
      title={rt("settings.hotkeyTitle")}
    >
      {recording ? rt("settings.hotkeyRecording") : value}
    </button>
  );
}

function PolicyCard({
  policy,
  onChange,
  onDelete,
}: {
  policy: AppCleanupPolicy;
  onChange: (patch: Partial<AppCleanupPolicy>) => void;
  onDelete: () => void;
}) {
  const [ruleInput, setRuleInput] = useState("");
  const pt = useT();

  const toggleType = (t: string) => {
    const has = policy.contentTypes.includes(t);
    onChange({
      contentTypes: has
        ? policy.contentTypes.filter((x) => x !== t)
        : [...policy.contentTypes, t],
    });
  };

  const addRule = () => {
    const r = ruleInput.trim();
    if (!r || policy.cleanupRules.includes(r)) return;
    onChange({ cleanupRules: [...policy.cleanupRules, r] });
    setRuleInput("");
  };

  const removeRule = (r: string) =>
    onChange({ cleanupRules: policy.cleanupRules.filter((x) => x !== r) });

  return (
    <div className="policy-card">
      <div className="policy-card__head">
        <button
          className={`switch ${policy.enabled ? "on" : ""}`}
          onClick={() => onChange({ enabled: !policy.enabled })}
          title={pt("settings.policyEnabled")}
        />
        <select
          value={policy.action}
          onChange={(e) =>
            onChange({ action: e.target.value === "ignore" ? "ignore" : "clean" })
          }
        >
          <option value="ignore">{pt("settings.policyAction.ignore")}</option>
          <option value="clean">{pt("settings.policyAction.clean")}</option>
        </select>
        <button className="btn btn--danger" onClick={onDelete} title={pt("settings.deletePolicy")}>
          <Trash2 size={13} />
        </button>
      </div>

      <div className="policy-card__row">
        <input
          className="ignore-list__input"
          value={policy.appName}
          placeholder={pt("settings.policyAppNamePlaceholder")}
          onChange={(e) => onChange({ appName: e.target.value })}
        />
        <input
          className="ignore-list__input"
          value={policy.appPath}
          placeholder={pt("settings.policyAppPathPlaceholder")}
          onChange={(e) => onChange({ appPath: e.target.value })}
        />
      </div>

      <div className="policy-card__types">
        {CONTENT_TYPES.map((t) => (
          <label key={t.value} className="policy-type">
            <input
              type="checkbox"
              checked={policy.contentTypes.includes(t.value)}
              onChange={() => toggleType(t.value)}
            />
            {pt(t.labelKey)}
          </label>
        ))}
      </div>

      {policy.action === "clean" && (
        <div className="ignore-list">
          <div className="ignore-list__row">
            <input
              className="ignore-list__input"
              value={ruleInput}
              placeholder={pt("settings.policyRegexPlaceholder")}
              onChange={(e) => setRuleInput(e.target.value)}
              onKeyDown={(e) => {
                if (e.nativeEvent.isComposing) return;
                if (e.key === "Enter") addRule();
              }}
            />
            <button className="btn" onClick={addRule}>
              <Plus size={13} /> {pt("action.add")}
            </button>
          </div>
          {policy.cleanupRules.length > 0 && (
            <div className="ignore-list__chips">
              {policy.cleanupRules.map((pat) => (
                <span className="ignore-chip" key={pat}>
                  <span>{pat}</span>
                  <button onClick={() => removeRule(pat)}>
                    <X size={12} />
                  </button>
                </span>
              ))}
            </div>
          )}
        </div>
      )}
    </div>
  );
}

const RELEASE_URL = "https://github.com/wj5666619/phraseperch/releases/latest";

export default function SettingsPanel({
  onChanged,
}: {
  onChanged?: () => void;
}) {
  const t = useT();
  const lang = useLang();
  const [activeSection, setActiveSection] = useState("general");
  const [settings, setSettings] = useState<Settings | null>(null);
  const [recording, setRecording] = useState<HotkeyField | null>(null);
  const [hotkeyError, setHotkeyError] = useState("");
  const [failedFields, setFailedFields] = useState<Set<string>>(new Set());
  const [appInput, setAppInput] = useState("");
  const [customInput, setCustomInput] = useState("");
  const [updateStatus, setUpdateStatus] = useState<UpdateStatus | null>(null);
  const [updateChecking, setUpdateChecking] = useState(false);
  const [updateBusy, setUpdateBusy] = useState(false);
  const [updatePhase, setUpdatePhase] = useState<"idle" | "downloading" | "ready">("idle");
  const [updateProgress, setUpdateProgress] = useState<{ downloaded: number; total: number | null } | null>(null);
  const [updateError, setUpdateError] = useState("");
  const updateCheckRef = useRef<Promise<UpdateStatus> | null>(null);
  const [importing, setImporting] = useState(false);
  const [importResult, setImportResult] = useState<ImportResult | null>(null);
  const [importProgress, setImportProgress] = useState<{ done: number; total: number } | null>(null);
  const [backupDataBusy, setBackupDataBusy] = useState(false);
  const [backupDataResult, setBackupDataResult] = useState<BackupResult | null>(null);
  const [backupDataError, setBackupDataError] = useState("");
  // 自动备份：立即备份的结果提示与忙碌态
  const [autoBusy, setAutoBusy] = useState(false);
  const [autoMsg, setAutoMsg] = useState("");
  const [importError, setImportError] = useState("");
  const [backupBusy, setBackupBusy] = useState(false);
  const [backupMsg, setBackupMsg] = useState("");
  const [backupError, setBackupError] = useState("");
  const [settingsError, setSettingsError] = useState("");
  const [mergeBusy, setMergeBusy] = useState(false);
  const [mergeMsg, setMergeMsg] = useState("");
  const [lanStatus, setLanStatus] = useState<LanStatus | null>(null);
  const [lanMsgList, setLanMsgList] = useState<LanMessage[]>([]);
  const [lanDevices, setLanDevices] = useState<DeviceInfo[]>([]);
  const [lanPeers, setLanPeers] = useState<LanPeer[]>([]);
  const [lanPairBusy, setLanPairBusy] = useState("");
  const [lanPairMsg, setLanPairMsg] = useState("");
  const [lanAddrs, setLanAddrs] = useState<string[]>([]);
  // 设置页检索：90+ 开关靠滚动找太费劲，检索命中后跨分区平铺、按分区归组展示。
  const [settingsQuery, setSettingsQuery] = useState("");
  const settingsContentRef = useRef<HTMLDivElement | null>(null);
  const [hitRows, setHitRows] = useState(0);
  const searching = useMemo(() => normalizeQuery(settingsQuery).length > 0, [settingsQuery]);
  const [lanSend, setLanSend] = useState("");
  const [lanError, setLanError] = useState("");
  const [lanQrOpen, setLanQrOpen] = useState(false);
  const [lanAdvanced, setLanAdvanced] = useState(false);
  // 局域网这一屏原来一口气排 12+ 个控件，滚动条拉半天找不到重点。拆成「服务 / 手机网页 / 接收与通知」三段，
  // 服务常显，另外两段默认收起。
  const [lanWebOpen, setLanWebOpen] = useState(false);
  const [lanRecvOpen, setLanRecvOpen] = useState(false);
  const [lanHint, setLanHint] = useState("");
  const [lanPortDraft, setLanPortDraft] = useState("");
  const [lanFileBusy, setLanFileBusy] = useState(false);
  const lanChatRef = useRef<HTMLDivElement | null>(null);
  const [autoStatus, setAutoStatus] = useState<AutostartStatus | null>(null);
  const [clipHistory, setClipHistory] = useState<ClipboardHistoryStatus | null>(null);
  const [themePacks, setThemePacks] = useState<ThemePack[]>([]);
  const [themeError, setThemeError] = useState("");
  const [sysError, setSysError] = useState("");
  const [elevatedBusy, setElevatedBusy] = useState(false);
  const [encStatus, setEncStatus] = useState<EncStatus | null>(null);
  const [encBusy, setEncBusy] = useState(false);
  const [encError, setEncError] = useState("");
  const [encPw, setEncPw] = useState("");
  const [encPw2, setEncPw2] = useState("");
  const [encOldPw, setEncOldPw] = useState("");
  const [resetBusy, setResetBusy] = useState(false);
  const [confirmReset, setConfirmReset] = useState(false);
  // 版本记录（文字归档）：默认收起，展开后只列版号 / 日期 / 一句话摘要，不涉及任何构建产物。
  const [versionsOpen, setVersionsOpen] = useState(false);
  const [cacheBusy, setCacheBusy] = useState(false);
  const [cacheMsg, setCacheMsg] = useState("");

  useEffect(() => {
    api.getSettings().then((s) => {
      setSettings(s);
      // 仅当开启「启动时自动检查更新」才拉取更新状态；关闭时由手动按钮触发
      if (s.auto_update_check) {
        api
          .getUpdateStatus()
          .then((st) => {
            // 自动检查失败静默：不把失败态强提示给用户，保留未检查状态
            if (st.status !== "failed") setUpdateStatus(st);
            // 开启「自动下载更新」且检测到新版本时，后台自动拉取安装包；安装仍需确认
            if (st.status === "available" && s.auto_download_update) {
              maybeAutoDownload(st);
            }
          })
          .catch(() => {});
      }
    });
    api.encryptionStatus().then(setEncStatus);
    api.lanStatus().then(setLanStatus);
    api.lanMessages().then(setLanMsgList);
    api.lanDevices().then(setLanDevices);
    api.lanLocalAddrs().then(setLanAddrs);
    api.lanPeers().then(setLanPeers).catch(() => {});
    api.adminStatus().then(setAutoStatus);
    api.clipboardHistory().then(setClipHistory);
    api.listThemes().then(setThemePacks);
    const unlistenHotkey = listen<string[]>("hotkey-failed", (e) =>
      setFailedFields(new Set(e.payload))
    );
    const unlistenProgress = listen<{ downloaded: number; total: number | null }>(
      "update-download-progress",
      (e) => setUpdateProgress(e.payload)
    );
    const unlistenFinished = listen("update-download-finished", () => {
      setUpdatePhase("ready");
      setUpdateProgress(null);
    });
    return () => {
      unlistenHotkey.then((fn) => fn());
      unlistenProgress.then((fn) => fn());
      unlistenFinished.then((fn) => fn());
    };
  }, []);

  // 附近设备轮询：局域网服务开启时每 4 秒刷新一次；发现失败保持静默，不打扰设置页。
  const lanEnabledForPeers = settings?.lan_enabled ?? false;
  useEffect(() => {
    if (!lanEnabledForPeers) {
      setLanPeers([]);
      return;
    }
    let stopped = false;
    const tick = () => {
      api
        .lanPeers()
        .then((list) => {
          if (!stopped) setLanPeers(list);
        })
        .catch(() => {});
    };
    tick();
    const timer = window.setInterval(tick, 4000);
    return () => {
      stopped = true;
      window.clearInterval(timer);
    };
  }, [lanEnabledForPeers]);

  // 已安装主题（store-*）：拉取包内 CSS 注入 <style>，并在 body 挂作用域类。
  // 注意：hooks 必须在任何 early return 之前无条件调用，否则首屏 settings=null 与
  // 加载后渲染的 hook 数量不一致会触发 React #310。
  const activeTheme = settings?.theme;
  useEffect(() => {
    if (!activeTheme || !activeTheme.startsWith("store-")) return;
    const styleId = `installed-theme-${activeTheme}`;
    const bodyClass = `theme-${activeTheme}`;
    // 清理其他已安装主题样式与作用域类，避免多包 CSS 叠加
    document
      .querySelectorAll('style[id^="installed-theme-store-"]')
      .forEach((el) => {
        if (el.id !== styleId) el.remove();
      });
    document.body.classList.remove(
      ...[...document.body.classList].filter(
        (c) => c.startsWith("theme-store-") && c !== bodyClass
      )
    );
    let cancelled = false;
    api
      .getInstalledThemeCss(activeTheme)
      .then((css) => {
        if (cancelled) return;
        let style = document.getElementById(styleId) as HTMLStyleElement | null;
        if (!style) {
          style = document.createElement("style");
          style.id = styleId;
          document.head.appendChild(style);
        }
        style.textContent = css;
        document.body.classList.add(bodyClass);
      })
      .catch(() => {
        document.getElementById(styleId)?.remove();
      });
    return () => {
      cancelled = true;
    };
  }, [activeTheme]);

  // 非 store 主题时清理残留的已安装主题样式与作用域类。
  useEffect(() => {
    if (activeTheme && activeTheme.startsWith("store-")) return;
    document
      .querySelectorAll('style[id^="installed-theme-store-"]')
      .forEach((el) => el.remove());
    document.body.classList.remove(
      ...[...document.body.classList].filter((c) => c.startsWith("theme-store-"))
    );
  }, [activeTheme]);

  // 局域网启用时轻量轮询消息流与设备状态，保持对话实时刷新。
  const lanEnabled = settings?.lan_enabled ?? false;
  useEffect(() => {
    if (!lanEnabled) return;
    const timer = setInterval(() => {
      void refreshLan();
    }, 3000);
    return () => clearInterval(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [lanEnabled]);

  // 新消息到达后对话流滚动到底部。
  useEffect(() => {
    const el = lanChatRef.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [lanMsgList]);

  // 命中行数只在检索态需要（用于空态提示），直接数渲染后的行，避免再维护一份索引。
  // 注意：hooks 必须全部位于 `if (!settings)` 早返回之前，否则首次渲染与加载完成后
  // 的 hook 数量不一致，React 会直接抛 #310 让整个面板白屏。
  useEffect(() => {
    if (!searching) {
      setHitRows(0);
      return;
    }
    const rows = settingsContentRef.current?.querySelectorAll(".settings-row").length ?? 0;
    setHitRows(rows);
  }, [searching, settingsQuery, settings, activeSection]);

  // 进入检索态时回到顶部，避免停在半截内容里看不到首条命中。
  const wasSearching = useRef(false);
  useEffect(() => {
    if (searching && !wasSearching.current) {
      settingsContentRef.current?.scrollTo({ top: 0 });
    }
    wasSearching.current = searching;
  }, [searching]);

  if (!settings) return <div className="panel-loading">{t("state.loading")}</div>;

  const applyTheme = (s: Settings) => {
    const skin = SKINS.some((x) => x.value === s.theme) ? s.theme : "sticky";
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
      document.body.style.removeProperty("--accent-soft");
      document.body.style.removeProperty("--accent-on");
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

  const APPEARANCE_KEYS = [
    "theme",
    "color_mode",
    "background_opacity",
    "background_image_opacity",
    "show_app_border",
    "compact_mode",
    "font_size",
    "split_view",
    "custom_background",
    "accent_palette",
  ];

  const update = <K extends keyof Settings>(key: K, value: Settings[K]): Promise<void> => {
    const prev = settings;
    const next = { ...prev, [key]: value };
    setSettings(next);
    setSettingsError("");
    if (APPEARANCE_KEYS.includes(key as string)) {
      applyTheme(next);
    }
    return api
      .saveSettings(next)
      .catch((e) => {
        setSettingsError(String(e));
        setSettings(prev);
        if (APPEARANCE_KEYS.includes(key as string)) {
          applyTheme(prev);
        }
      })
      .finally(() => onChanged?.());
  };

  const conflictWith = (field: HotkeyField, accel: string) =>
    HOTKEY_FIELDS.some((f) => f.key !== field && settings[f.key] === accel);

  const updateErrorText = (key: string) => {
    const map: Record<string, string> = {
      network: t("settings.err.network"),
      signature: t("settings.err.signature"),
      manifest: t("settings.err.manifest"),
      arch: t("settings.err.arch"),
      install: t("settings.err.install"),
      unknown: t("settings.err.unknown"),
    };
    return map[key] ?? t("settings.err.unknown");
  };

  const checkUpdate = () => {
    if (!updateCheckRef.current) {
      setUpdateChecking(true);
      updateCheckRef.current = api
        .getUpdateStatus()
        .then((status) => {
          setUpdateStatus(status);
          setUpdateError(status.status === "failed" ? status.note : "");
          maybeAutoDownload(status);
          return status;
        })
        .catch((e) => {
          setUpdateError(typeof e === "string" ? e : "unknown");
          throw e;
        })
        .finally(() => {
          setUpdateChecking(false);
          updateCheckRef.current = null;
        });
    }
    return updateCheckRef.current;
  };

  // 检测到新版本且开启自动下载时，后台自动拉取安装包；忙/下载中不重复触发
  const maybeAutoDownload = (status: UpdateStatus) => {
    if (status.status !== "available") return;
    if (!settings?.auto_download_update) return;
    if (updateBusy || updatePhase === "downloading") return;
    void startDownload();
  };

  const refreshUpdate = () => {
    setUpdatePhase("idle");
    setUpdateProgress(null);
    setUpdateError("");
    void checkUpdate();
  };

  const startDownload = async () => {
    setUpdateBusy(true);
    setUpdateError("");
    setUpdatePhase("downloading");
    setUpdateProgress(null);
    try {
      await api.downloadAndInstall();
      setUpdatePhase("ready");
    } catch (e) {
      setUpdateBusy(false);
      setUpdatePhase("idle");
      setUpdateProgress(null);
      setUpdateError(typeof e === "string" ? e : "unknown");
    }
  };

  const openRelease = () => {
    void api.openExternalUrl(RELEASE_URL);
  };

  const downloadPercent = () => {
    if (!updateProgress) return 0;
    if (updateProgress.total && updateProgress.total > 0) {
      return Math.min(100, Math.round((updateProgress.downloaded / updateProgress.total) * 100));
    }
    return 0;
  };

  const doMerge = async () => {
    setMergeBusy(true);
    setMergeMsg("");
    try {
      const [groups, removed] = await api.mergeDuplicates();
      setMergeMsg(
        t("merge.done")
          .replace("{g}", String(groups))
          .replace("{n}", String(removed))
      );
    } catch (e) {
      setMergeMsg(String(e));
    } finally {
      setMergeBusy(false);
    }
  };

  const refreshLan = async () => {
    try {
      const s = await api.lanStatus();
      setLanStatus(s);
      setLanMsgList(await api.lanMessages());
      setLanDevices(await api.lanDevices());
      setLanAddrs(await api.lanLocalAddrs());
    } catch (e) {
      setLanError(String(e));
    }
  };

  const toggleLan = async (on: boolean) => {
    setLanError("");
    try {
      if (on) {
        // 先起服务、成功后再落盘开关，避免“开关已开但服务没起来”在下次启动反复重试。
        await api.lanStart();
        await update("lan_enabled", true);
      } else {
        await api.lanStop();
        await update("lan_enabled", false);
      }
      await refreshLan();
    } catch (e) {
      setLanError(String(e));
      await update("lan_enabled", false).catch(() => {});
      await refreshLan();
    }
  };

  const doLanSend = async () => {
    const text = lanSend.trim();
    if (!text) return;
    try {
      await api.lanSendText(text);
      setLanSend("");
      await refreshLan();
    } catch (e) {
      setLanError(String(e));
    }
  };

  const openLanFolder = async () => {
    try {
      await api.lanOpenFolder();
    } catch (e) {
      setLanError(String(e));
    }
  };

  const copyLanToken = async () => {
    if (lanStatus?.token) {
      await api.copyText(lanStatus.token);
      setLanHint(t("settings.lan.copied"));
    }
  };

  // 保存目录直接调系统文件夹选择器，避免手敲路径打错盘符
  const chooseLanDir = async () => {
    try {
      const picked = await open({
        directory: true,
        multiple: false,
        title: t("settings.lanSaveDir"),
      });
      if (typeof picked === "string" && picked) {
        await update("lan_save_dir", picked);
        setLanHint(t("settings.lan.dirPicked"));
      }
    } catch (e) {
      setLanError(String(e));
    }
  };

  const clearLanHistory = async () => {
    try {
      await api.lanClearHistory();
      setLanMsgList([]);
      setLanHint(t("settings.lan.historyCleared"));
    } catch (e) {
      setLanError(String(e));
    }
  };

  // 一键配对：把发现到的设备设为推送目标，并向它换取令牌（对方需在配对窗口内）。
  const pairWithPeer = async (peer: LanPeer) => {
    setLanError("");
    setLanPairMsg("");
    setLanPairBusy(peer.id);
    try {
      const applied = await api.lanPairApply(peer.host);
      const fresh = await api.getSettings();
      setSettings(fresh);
      setLanPairMsg(
        t("settings.lanPairDone").replace("{name}", applied.name || peer.name)
      );
    } catch (e) {
      setLanError(String(e));
    } finally {
      setLanPairBusy("");
    }
  };

  // 打开本机的自助配对窗口：窗口内对端才能取走令牌，过期自动失效。
  const openPairWindow = async () => {
    setLanError("");
    try {
      const until = await api.lanPairOpen(120);
      const fresh = await api.getSettings();
      setSettings(fresh);
      const mins = Math.max(1, Math.round((until - Date.now()) / 60000));
      setLanPairMsg(t("settings.lanPairOpened").replace("{m}", String(mins)));
    } catch (e) {
      setLanError(String(e));
    }
  };

  const doRestartAsAdmin = async () => {
    setSysError("");
    try {
      await api.restartAsAdmin();
    } catch (e) {
      setSysError(String(e));
    }
  };

  const doToggleElevatedAutostart = async (install: boolean) => {
    setSysError("");
    setElevatedBusy(true);
    try {
      await api.elevatedAutostartSet(install);
      await api.adminStatus().then(setAutoStatus);
    } catch (e) {
      setSysError(String(e));
    } finally {
      setElevatedBusy(false);
    }
  };

  const doToggleClipHistory = async (enabled: boolean) => {
    try {
      await api.setClipboardHistory(enabled);
      setClipHistory(await api.clipboardHistory());
    } catch (e) {
      setSysError(String(e));
    }
  };

  const doRestartExplorer = async () => {
    setSysError("");
    try {
      await api.restartExplorer();
    } catch (e) {
      setSysError(String(e));
    }
  };

  const doImportTheme = async () => {
    setThemeError("");
    const selected = await open({
      filters: [{ name: "Theme", extensions: ["zip", "json"] }],
      multiple: false,
    });
    if (typeof selected !== "string" || !selected) return;
    try {
      await api.installTheme(selected);
      setThemePacks(await api.listThemes());
    } catch (e) {
      setThemeError(String(e));
    }
  };

  const doUninstallTheme = async (id: string) => {
    setThemeError("");
    try {
      await api.uninstallTheme(id);
      document.getElementById(`installed-theme-${id}`)?.remove();
      if (settings?.theme === id) {
        update("theme", "sticky");
      }
      setThemePacks(await api.listThemes());
    } catch (e) {
      setThemeError(String(e));
    }
  };

  const packName = (p: ThemePack) => p.name.zh || p.name.en || p.packageId;

  const applyThemePack = (p: ThemePack) => {
    if (p.skin) {
      update("theme", p.skin);
    }
    if (p.accent) {
      update(
        "accent_palette",
        p.accent.startsWith("#") ? `custom:${p.accent}` : p.accent
      );
    }
    if (!p.skin && !p.accent) {
      // 新 ZIP 包：持久化 store-id，CSS 注入由主题样式 effect 处理
      update("theme", p.id);
    }
  };


  const refreshEnc = async () => {
    const st = await api.encryptionStatus();
    setEncStatus(st);
  };

  const encGuard = (): string | null => {
    if (!encPw) return t("settings.encEmpty");
    if (encPw !== encPw2) return t("settings.encMismatch");
    return null;
  };

  const doSetupEnc = async () => {
    const err = encGuard();
    if (err) {
      setEncError(err);
      return;
    }
    setEncBusy(true);
    setEncError("");
    try {
      await api.setupEncryption(encPw);
      setEncPw("");
      setEncPw2("");
      await refreshEnc();
    } catch (e) {
      setEncError(String(e));
    } finally {
      setEncBusy(false);
    }
  };

  const doUnlockEnc = async () => {
    setEncBusy(true);
    setEncError("");
    try {
      await api.unlock(encPw);
      setEncPw("");
      await refreshEnc();
    } catch (e) {
      setEncError(String(e));
    } finally {
      setEncBusy(false);
    }
  };

  const doLockEnc = async () => {
    setEncBusy(true);
    setEncError("");
    try {
      await api.lock();
      await refreshEnc();
    } catch (e) {
      setEncError(String(e));
    } finally {
      setEncBusy(false);
    }
  };

  const doChangeEnc = async () => {
    const err = encGuard();
    if (err) {
      setEncError(err);
      return;
    }
    setEncBusy(true);
    setEncError("");
    try {
      await api.changeEncryptionPassword(encOldPw, encPw);
      setEncOldPw("");
      setEncPw("");
      setEncPw2("");
      await refreshEnc();
    } catch (e) {
      setEncError(String(e));
    } finally {
      setEncBusy(false);
    }
  };

  const doResetEnc = async () => {
    setEncBusy(true);
    setEncError("");
    try {
      await api.resetEncryption();
      setEncOldPw("");
      setEncPw("");
      setEncPw2("");
      await refreshEnc();
    } catch (e) {
      setEncError(String(e));
    } finally {
      setEncBusy(false);
    }
  };

  const doImport = async (kind: "ditto" | "maccy") => {
    const filters =
      kind === "ditto"
        ? [{ name: "Ditto", extensions: ["db", "sqlite", "sqlite3"] }]
        : [{ name: "Maccy", extensions: ["sqlite", "sqlite3", "db", "history"] }];
    const selected = await open({ filters, multiple: false });
    if (typeof selected !== "string" || !selected) return;
    setImporting(true);
    setImportError("");
    setImportResult(null);
    setImportProgress({ done: 0, total: 0 });
    const unlisten = await listen<{ done: number; total: number }>(
      "history-import-progress",
      (ev) => setImportProgress(ev.payload),
    );
    try {
      const res = await api.importHistoryDb(selected);
      setImportResult(res);
      onChanged?.();
    } catch (e) {
      setImportError(String(e));
    } finally {
      unlisten();
      setImportProgress(null);
      setImporting(false);
    }
  };

  const doExportSettings = async () => {
    const path = await save({
      filters: [{ name: "JSON", extensions: ["json"] }],
      defaultPath: "phraseperch-settings.json",
    });
    if (typeof path !== "string" || !path) return;
    setBackupBusy(true);
    setBackupError("");
    setBackupMsg("");
    try {
      await api.exportSettingsToFile(path);
      setBackupMsg(t("backup.exported"));
    } catch (e) {
      setBackupError(String(e));
    } finally {
      setBackupBusy(false);
    }
  };

  const doCopySettings = async () => {
    setBackupBusy(true);
    setBackupError("");
    setBackupMsg("");
    try {
      const json = await api.exportSettings();
      await api.copyText(json);
      setBackupMsg(t("backup.copied"));
    } catch (e) {
      setBackupError(String(e));
    } finally {
      setBackupBusy(false);
    }
  };

  const doImportSettings = async () => {
    const selected = await open({
      filters: [{ name: "JSON", extensions: ["json"] }],
      multiple: false,
    });
    if (typeof selected !== "string" || !selected) return;
    setBackupBusy(true);
    setBackupError("");
    setBackupMsg("");
    try {
      const next = await api.importSettingsFromFile(selected);
      setSettings(next);
      applyTheme(next);
      setBackupMsg(t("backup.imported"));
      onChanged?.();
    } catch (e) {
      setBackupError(String(e));
    } finally {
      setBackupBusy(false);
    }
  };

  const doOpenDataFolder = async () => {
    try {
      await api.openDataFolder();
    } catch (e) {
      setBackupError(String(e));
    }
  };

  const doCleanupCache = async () => {
    setCacheBusy(true);
    setCacheMsg("");
    try {
      const removed = await api.cleanupImageCache();
      setCacheMsg(t("backup.cacheCleaned").replace("{n}", String(removed)));
    } catch (e) {
      setCacheMsg(String(e));
    } finally {
      setCacheBusy(false);
    }
  };

  const doResetSettings = async () => {
    setResetBusy(true);
    setBackupError("");
    try {
      const next = await api.resetSettings();
      setSettings(next);
      applyTheme(next);
      setConfirmReset(false);
      onChanged?.();
    } catch (e) {
      setBackupError(String(e));
    } finally {
      setResetBusy(false);
    }
  };

  const doExportBackup = async () => {
    const path = await save({
      filters: [{ name: "JSON", extensions: ["json"] }],
      defaultPath: "phraseperch-backup.json",
    });
    if (typeof path !== "string" || !path) return;
    setBackupDataBusy(true);
    setBackupDataError("");
    setBackupDataResult(null);
    try {
      await api.exportBackupToFile(path);
    } catch (e) {
      setBackupDataError(String(e));
    } finally {
      setBackupDataBusy(false);
    }
  };

  const doImportBackup = async () => {
    const selected = await open({
      filters: [{ name: "JSON", extensions: ["json"] }],
      multiple: false,
    });
    if (typeof selected !== "string" || !selected) return;
    setBackupDataBusy(true);
    setBackupDataError("");
    setBackupDataResult(null);
    try {
      const res = await api.importBackupFromFile(selected);
      setBackupDataResult(res);
      onChanged?.();
    } catch (e) {
      setBackupDataError(String(e));
    } finally {
      setBackupDataBusy(false);
    }
  };

  const doAutoBackupNow = async () => {
    setAutoBusy(true);
    setAutoMsg("");
    try {
      const name = await api.autoBackupRun();
      setAutoMsg(t("backup.autoDone").replace("{name}", name));
      onChanged?.();
    } catch (e) {
      setAutoMsg(t("backup.autoFail").replace("{e}", String(e)));
    } finally {
      setAutoBusy(false);
    }
  };

  const doPickAutoDir = async () => {
    const dir = await open({ directory: true });
    if (typeof dir !== "string" || !dir) return;
    update("auto_backup_dir", dir);
  };

  const labelOf = (field: HotkeyField) =>
    t(HOTKEY_FIELDS.find((f) => f.key === field)?.labelKey ?? "");

  const startRecord = (field: HotkeyField) => {
    setHotkeyError("");
    setRecording((cur) => (cur === field ? null : field));
  };

  const capture = (field: HotkeyField) => (e: React.KeyboardEvent) => {
    const accel = serializeHotkey(e);
    if (accel === null) return;
    setRecording(null);
    if (accel === "") {
      setHotkeyError(t("settings.hotkeyErrorModifier"));
      return;
    }
    if (conflictWith(field, accel)) {
      setHotkeyError(t("settings.hotkeyConflict").replace("{name}", labelOf(field)));
      return;
    }
    setHotkeyError("");
    update(field, accel);
  };

  const normApp = (name: string) =>
    name.trim().toLowerCase().replace(/\.exe$/i, "");

  const addIgnored = () => {
    const raw = appInput.trim();
    if (!raw) return;
    const next = settings.ignore_apps.filter((a) => normApp(a) !== normApp(raw));
    next.push(raw);
    setAppInput("");
    update("ignore_apps", next);
  };

  const removeIgnored = (name: string) => {
    update(
      "ignore_apps",
      settings.ignore_apps.filter((a) => a !== name)
    );
  };

  const updatePolicy = (id: string, patch: Partial<AppCleanupPolicy>) => {
    update(
      "app_cleanup_policies",
      settings.app_cleanup_policies.map((p) =>
        p.id === id ? { ...p, ...patch } : p
      )
    );
  };

  const addPolicy = () => {
    const id = `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
    const policy: AppCleanupPolicy = {
      id,
      enabled: true,
      appName: "",
      appPath: "",
      action: "clean",
      contentTypes: CONTENT_TYPES.map((t) => t.value),
      cleanupRules: [],
    };
    update("app_cleanup_policies", [...settings.app_cleanup_policies, policy]);
  };

  const removePolicy = (id: string) => {
    update(
      "app_cleanup_policies",
      settings.app_cleanup_policies.filter((p) => p.id !== id)
    );
  };

  const lanQr = buildLanQr({
    host: lanStatus?.ip ?? "",
    port: lanStatus?.port ?? 0,
    token: lanStatus?.token ?? "",
  });

  // 手机浏览器地址：在同一 Wi-Fi 下打开就能收发文本/文件
  const lanWebUrl =
    lanStatus?.enabled && lanStatus.ip ? `http://${lanStatus.ip}:${lanStatus.port}/` : "";
  // 扫码直接带上令牌，省掉「电脑上点允许配对」这一步；二维码默认隐藏，含凭据
  const lanWebQrValue = lanWebUrl
    ? lanWebUrl + (lanStatus?.token ? "?token=" + encodeURIComponent(lanStatus.token) : "")
    : "";

  const addCustomPattern = () => {
    const raw = customInput.trim();
    if (!raw) return;
    if (settings.custom_mask_patterns.includes(raw)) return;
    update("custom_mask_patterns", [...settings.custom_mask_patterns, raw]);
    setCustomInput("");
  };

  const removeCustomPattern = (pat: string) => {
    update(
      "custom_mask_patterns",
      settings.custom_mask_patterns.filter((p) => p !== pat)
    );
  };

  const pickBackground = async () => {
    const selected = await open({
      filters: [{ name: t("settings.imageFilter"), extensions: ["png", "jpg", "jpeg", "gif", "webp", "bmp"] }],
      multiple: false,
    });
    if (typeof selected === "string" && selected) {
      try {
        const path = await api.setBackground(selected);
        update("custom_background", path);
      } catch (e) {
        setSettingsError(String(e));
      }
    }
  };

  const clearBackground = async () => {
    try {
      const path = await api.setBackground(null);
      update("custom_background", path);
    } catch (e) {
      setSettingsError(String(e));
    }
  };

  // 分区显隐：检索态下一律展开，让命中项跨分区出现。
  const hid = (key: string) => !searching && activeSection !== key;

  return (
    <SettingsSearchCtx.Provider value={settingsQuery}>
    <div className="settings-panel settings-panel--split">
      <nav className="settings-nav">
        {SECTION_GROUPS.map((g) => (
          <div key={g.key} className="settings-nav__group">
            <div className="settings-nav__title">{t(g.titleKey)}</div>
            {SECTIONS.filter((s) => s.group === g.key).map((s) => (
              <button
                key={s.key}
                className={`settings-nav__item${activeSection === s.key ? " active" : ""}`}
                onClick={() => setActiveSection(s.key)}
              >
                <span>{t(s.titleKey)}</span>
                <ChevronRight size={14} />
              </button>
            ))}
          </div>
        ))}
        <div className="settings-search">
          <Search size={14} className="settings-search__icon" />
          <input
            className="settings-search__input"
            value={settingsQuery}
            placeholder={t("settings.search.placeholder")}
            onChange={(e) => setSettingsQuery(e.target.value)}
            spellCheck={false}
          />
          {searching && (
            <span className="settings-search__count">
              {t("settings.search.count").replace("{n}", String(hitRows))}
            </span>
          )}
          {settingsQuery && (
            <button
              type="button"
              className="settings-search__clear"
              onClick={() => setSettingsQuery("")}
              title={t("settings.search.clear")}
            >
              <X size={13} />
            </button>
          )}
        </div>
      </nav>
      <div
        className={`settings-content${searching ? " settings-content--searching" : ""}`}
        ref={settingsContentRef}
      >
      {searching && hitRows === 0 && (
        <div className="settings-search__empty">{t("settings.search.empty")}</div>
      )}
      {settingsError && <div className="hotkey-error">{settingsError}</div>}
      <Group title={t("settings.group.general")} hidden={hid("general")}>
        <Row label={t("settings.language")}>
          <select
            value={settings.language}
            onChange={(e) => update("language", e.target.value)}
          >
            <option value="zh">{t("settings.lang.zh")}</option>
            <option value="en">{t("settings.lang.en")}</option>
          </select>
        </Row>
        <Row label={t("settings.deleteAfterPaste")} desc={t("settings.deleteAfterPaste.desc")}>
          <button
            className={`switch ${settings.delete_after_paste ? "on" : ""}`}
            onClick={() => update("delete_after_paste", !settings.delete_after_paste)}
          />
        </Row>
        <Row label={t("settings.moveToTop")} desc={t("settings.moveToTop.desc")}>
          <button
            className={`switch ${settings.move_to_top_after_paste ? "on" : ""}`}
            onClick={() =>
              update("move_to_top_after_paste", !settings.move_to_top_after_paste)
            }
          />
        </Row>
        <Row label={t("settings.arrowKeys")} desc={t("settings.arrowKeys.desc")}>
          <button
            className={`switch ${settings.arrow_key_selection ? "on" : ""}`}
            onClick={() =>
              update("arrow_key_selection", !settings.arrow_key_selection)
            }
          />
        </Row>
        <Row label={t("settings.announcements")} desc={t("settings.announcements.desc")}>
          <button
            className={`switch ${settings.announcements_enabled ? "on" : ""}`}
            onClick={() =>
              update("announcements_enabled", !settings.announcements_enabled)
            }
          />
        </Row>
      </Group>

      <Group title={t("settings.group.system")} hidden={hid("system")}>
        <Row label={t("settings.autostart")} desc={t("settings.autostart.desc")}>
          <button
            className={`switch ${settings.autostart ? "on" : ""}`}
            onClick={() => update("autostart", !settings.autostart)}
          />
        </Row>
        <Row label={t("settings.adminStatus")} desc={t("settings.adminStatus.desc")}>
          <span className="settings-value">
            {autoStatus?.isAdmin ? t("settings.adminYes") : t("settings.adminNo")}
          </span>
        </Row>
        <Row label={t("settings.restartAsAdmin")} desc={t("settings.restartAsAdmin.desc")}>
          <div className="ignore-list__row">
            <span className="settings-value">
              {autoStatus?.hklm ? t("settings.registered") : t("settings.notRegistered")}
            </span>
            <button className="btn" onClick={doRestartAsAdmin}>
              {t("settings.restartAsAdminBtn")}
            </button>
          </div>
        </Row>
        <Row
          label={t("settings.elevatedAutostart")}
          desc={t("settings.elevatedAutostart.desc")}
        >
          <button
            className={`switch ${autoStatus?.taskInstalled ? "on" : ""}`}
            disabled={elevatedBusy}
            onClick={() => doToggleElevatedAutostart(!autoStatus?.taskInstalled)}
          />
        </Row>
        <Row label={t("settings.startMinimized")} desc={t("settings.startMinimized.desc")}>
          <button
            className={`switch ${settings.start_minimized ? "on" : ""}`}
            onClick={() => update("start_minimized", !settings.start_minimized)}
          />
        </Row>
        <Row label={t("settings.hideTray")} desc={t("settings.hideTray.desc")}>
          <button
            className={`switch ${settings.hide_tray_icon ? "on" : ""}`}
            onClick={() => update("hide_tray_icon", !settings.hide_tray_icon)}
          />
        </Row>
        <Row label={t("settings.edgeDocking")} desc={t("settings.edgeDocking.desc")}>
          <button
            className={`switch ${settings.edge_docking ? "on" : ""}`}
            onClick={() => update("edge_docking", !settings.edge_docking)}
          />
        </Row>
        <Row label={t("settings.followMouse")} desc={t("settings.followMouse.desc")}>
          <button
            className={`switch ${settings.follow_mouse ? "on" : ""}`}
            onClick={() => update("follow_mouse", !settings.follow_mouse)}
          />
        </Row>
        <Row label={t("settings.notify")} desc={t("settings.notify.desc")}>
          <button
            className={`switch ${settings.notify_enabled ? "on" : ""}`}
            onClick={() => update("notify_enabled", !settings.notify_enabled)}
          />
        </Row>
        <Row label={t("settings.soundCopy")} desc={t("settings.soundCopy.desc")}>
          <button
            className={`switch ${settings.sound_feedback ? "on" : ""}`}
            onClick={() => update("sound_feedback", !settings.sound_feedback)}
          />
        </Row>
        <Row label={t("settings.soundPaste")} desc={t("settings.soundPaste.desc")}>
          <button
            className={`switch ${settings.sound_paste ? "on" : ""}`}
            onClick={() => update("sound_paste", !settings.sound_paste)}
          />
        </Row>
        <Row label={t("settings.soundVolume")} desc={`${Math.round((settings.sound_volume || 0.12) * 100)}%`}>
          <input
            type="range"
            min={0}
            max={1}
            step={0.05}
            value={settings.sound_volume || 0.12}
            onChange={(e) => update("sound_volume", Number(e.target.value))}
          />
          <button
            className="btn"
            onClick={() => {
              const v = settings?.sound_volume ?? 0.12;
              playTick(true, v, 880);
              window.setTimeout(() => playTick(true, v, 620), 180);
            }}
          >
            {t("settings.soundPreview")}
          </button>
        </Row>
      </Group>

      <Group title={t("settings.group.clipboard")} hidden={hid("clipboard")}>
        <Row label={t("settings.deduplicate")} desc={t("settings.deduplicate.desc")}>
          <button
            className={`switch ${settings.deduplicate ? "on" : ""}`}
            onClick={() => update("deduplicate", !settings.deduplicate)}
          />
        </Row>
        <Row label={t("merge.title")} desc={t("merge.title.desc")}>
          <div className="override-actions">
            <button className="btn" disabled={mergeBusy} onClick={doMerge}>
              {t("merge.action")}
            </button>
          </div>
        </Row>
        {mergeMsg && <div className="ignore-list__hint">{mergeMsg}</div>}
        <Row label={t("settings.captureFiles")} desc={t("settings.captureFiles.desc")}>
          <button
            className={`switch ${settings.capture_files ? "on" : ""}`}
            onClick={() => update("capture_files", !settings.capture_files)}
          />
        </Row>
        <Row label={t("settings.captureRich")} desc={t("settings.captureRich.desc")}>
          <button
            className={`switch ${settings.capture_rich_text ? "on" : ""}`}
            onClick={() => update("capture_rich_text", !settings.capture_rich_text)}
          />
        </Row>
        <Row label={t("settings.cleanupDays")} desc={t("settings.cleanupDays.desc")}>
          <input
            type="number"
            min={0}
            step={1}
            className="number-input"
            value={settings.cleanup_days}
            onChange={(e) =>
              update("cleanup_days", Math.max(0, Math.floor(Number(e.target.value) || 0)))
            }
          />
        </Row>
        <Row label={t("settings.ocrEnabled")} desc={t("settings.ocrEnabled.desc")}>
          <button
            className={`switch ${settings.ocr_enabled ? "on" : ""}`}
            onClick={() => update("ocr_enabled", !settings.ocr_enabled)}
          />
        </Row>
        <Row label={t("settings.sequentialMode")} desc={t("settings.sequentialMode.desc")}>
          <button
            className={`switch ${settings.sequential_mode ? "on" : ""}`}
            onClick={() => update("sequential_mode", !settings.sequential_mode)}
          />
        </Row>
        <Row label={t("settings.richPreview")} desc={t("settings.richPreview.desc")}>
          <button
            className={`switch ${settings.show_rich_preview ? "on" : ""}`}
            onClick={() => update("show_rich_preview", !settings.show_rich_preview)}
          />
        </Row>
        <Row label={t("settings.numberPaste")} desc={t("settings.numberPaste.desc")}>
          <button
            className={`switch ${settings.number_paste ? "on" : ""}`}
            onClick={() => update("number_paste", !settings.number_paste)}
          />
        </Row>
        <Row
          label={t("settings.quickPasteModifier")}
          desc={t("settings.quickPasteModifier.desc")}
        >
          <select
            value={settings.quick_paste_modifier}
            disabled={!settings.number_paste}
            onChange={(e) => update("quick_paste_modifier", e.target.value)}
          >
            <option value="disabled">{t("settings.modifier.disabled")}</option>
            <option value="ctrl">{t("settings.modifier.ctrl")}</option>
            <option value="alt">{t("settings.modifier.alt")}</option>
            <option value="shift">{t("settings.modifier.shift")}</option>
            <option value="meta">{t("settings.modifier.meta")}</option>
          </select>
        </Row>
        <Row label={t("settings.pasteMethod")} desc={t("settings.pasteMethod.desc")}>
          <select
            value={settings.paste_method}
            onChange={(e) => update("paste_method", e.target.value)}
          >
            <option value="auto">{t("settings.pasteMethod.auto")}</option>
            <option value="ctrl_v">{t("settings.pasteMethod.ctrlV")}</option>
            <option value="shift_insert">{t("settings.pasteMethod.shiftInsert")}</option>
            <option value="game_mode">{t("settings.pasteMethod.gameMode")}</option>
          </select>
        </Row>
        <Row label={t("settings.tagManager")} desc={t("settings.tagManager.desc")}>
          <button
            className={`switch ${settings.tag_manager_enabled ? "on" : ""}`}
            onClick={() => update("tag_manager_enabled", !settings.tag_manager_enabled)}
          />
        </Row>
        <Row label={t("settings.persistent")} desc={t("settings.persistent.desc")}>
          <button
            className={`switch ${settings.persistent ? "on" : ""}`}
            onClick={() => update("persistent", !settings.persistent)}
          />
        </Row>
        <Row
          label={t("settings.limitEnabled")}
          desc={t("settings.limitEnabled.desc")}
          disabled={!settings.persistent}
        >
          <button
            className={`switch ${settings.persistent_limit_enabled ? "on" : ""}`}
            disabled={!settings.persistent}
            onClick={() => update("persistent_limit_enabled", !settings.persistent_limit_enabled)}
          />
        </Row>
        {settings.persistent && settings.persistent_limit_enabled && (
          <Row label={t("settings.limitCount")} desc={t("settings.limitCount.desc")}>
            <input
              type="number"
              min={1}
              max={10000}
              step={100}
              className="number-input"
              value={settings.persistent_limit}
              onChange={(e) =>
                update(
                  "persistent_limit",
                  Math.min(10000, Math.max(1, Math.floor(Number(e.target.value) || 1)))
                )
              }
            />
          </Row>
        )}
        <Row label={t("settings.lightMode")} desc={t("settings.lightMode.desc")}>
          <button
            className={`switch ${settings.light_mode_enabled ? "on" : ""}`}
            onClick={() => update("light_mode_enabled", !settings.light_mode_enabled)}
          />
        </Row>
        {settings.light_mode_enabled && (
          <Row label={t("settings.lightIdle")} desc={t("settings.lightIdle.desc")}>
            <input
              type="number"
              min={1}
              max={1440}
              step={1}
              className="number-input"
              value={settings.light_mode_idle_minutes}
              onChange={(e) =>
                update(
                  "light_mode_idle_minutes",
                  Math.min(1440, Math.max(1, Math.floor(Number(e.target.value) || 15)))
                )
              }
            />
          </Row>
        )}
      </Group>

      <Group title={t("settings.group.rules")} hidden={hid("rules")}>
        <Row label={t("settings.ignoredApps")} desc={t("settings.ignoredApps.desc")}>
          <div className="ignore-list">
            <div className="ignore-list__row">
              <input
                className="ignore-list__input"
                value={appInput}
                placeholder={t("settings.ignoreAppPlaceholder")}
                onChange={(e) => setAppInput(e.target.value)}
                onKeyDown={(e) => {
                  if (e.nativeEvent.isComposing) return;
                  if (e.key === "Enter") addIgnored();
                }}
              />
              <button className="btn" onClick={addIgnored}>
                {t("action.add")}
              </button>
            </div>
            {settings.ignore_apps.length > 0 && (
              <div className="ignore-list__chips">
                {settings.ignore_apps.map((app) => (
                  <span className="ignore-chip" key={app}>
                    <span>{app}</span>
                    <button onClick={() => removeIgnored(app)}>
                      <X size={12} />
                    </button>
                  </span>
                ))}
              </div>
            )}
            <div className="ignore-list__hint">
              {t("settings.hintIgnoreNormalize")}
            </div>
          </div>
        </Row>
        <Row
          label={t("settings.policyApps")}
          desc={t("settings.policyApps.desc")}
        >
          <div className="policy-list">
            {settings.app_cleanup_policies.map((p) => (
              <PolicyCard
                key={p.id}
                policy={p}
                onChange={(patch) => updatePolicy(p.id, patch)}
                onDelete={() => removePolicy(p.id)}
              />
            ))}
            <button className="btn" onClick={addPolicy}>
              <Plus size={13} /> {t("settings.addPolicy")}
            </button>
          </div>
        </Row>
      </Group>

      <Group title={t("settings.group.privacy")} hidden={hid("privacy")}>
        <Row label={t("settings.privacyMask")} desc={t("settings.privacyMask.desc")}>
          <button
            className={`switch ${settings.privacy_protection ? "on" : ""}`}
            onClick={() => update("privacy_protection", !settings.privacy_protection)}
          />
        </Row>
        <Row label={t("settings.maskPhone")} disabled={!settings.privacy_protection}>
          <button
            className={`switch ${settings.mask_phone ? "on" : ""}`}
            disabled={!settings.privacy_protection}
            onClick={() => update("mask_phone", !settings.mask_phone)}
          />
        </Row>
        <Row label={t("settings.maskEmail")} disabled={!settings.privacy_protection}>
          <button
            className={`switch ${settings.mask_email ? "on" : ""}`}
            disabled={!settings.privacy_protection}
            onClick={() => update("mask_email", !settings.mask_email)}
          />
        </Row>
        <Row label={t("settings.maskIdCard")} disabled={!settings.privacy_protection}>
          <button
            className={`switch ${settings.mask_id_card ? "on" : ""}`}
            disabled={!settings.privacy_protection}
            onClick={() => update("mask_id_card", !settings.mask_id_card)}
          />
        </Row>
        <Row label={t("settings.maskUrl")} disabled={!settings.privacy_protection}>
          <button
            className={`switch ${settings.mask_url ? "on" : ""}`}
            disabled={!settings.privacy_protection}
            onClick={() => update("mask_url", !settings.mask_url)}
          />
        </Row>
        <Row label={t("settings.maskSecret")} disabled={!settings.privacy_protection}>
          <button
            className={`switch ${settings.mask_secret ? "on" : ""}`}
            disabled={!settings.privacy_protection}
            onClick={() => update("mask_secret", !settings.mask_secret)}
          />
        </Row>
        <Row label={t("settings.maskPassword")} disabled={!settings.privacy_protection}>
          <button
            className={`switch ${settings.mask_password ? "on" : ""}`}
            disabled={!settings.privacy_protection}
            onClick={() => update("mask_password", !settings.mask_password)}
          />
        </Row>
        <Row label={t("settings.maskPrefix")} desc={t("settings.maskPrefix.desc")} disabled={!settings.privacy_protection}>
          <input
            type="number"
            min={0}
            max={20}
            disabled={!settings.privacy_protection}
            className="number-input"
            value={settings.mask_prefix_visible}
            onChange={(e) =>
              update(
                "mask_prefix_visible",
                Math.min(20, Math.max(0, Math.floor(Number(e.target.value) || 0)))
              )
            }
          />
        </Row>
        <Row label={t("settings.maskSuffix")} desc={t("settings.maskSuffix.desc")} disabled={!settings.privacy_protection}>
          <input
            type="number"
            min={0}
            max={20}
            disabled={!settings.privacy_protection}
            className="number-input"
            value={settings.mask_suffix_visible}
            onChange={(e) =>
              update(
                "mask_suffix_visible",
                Math.min(20, Math.max(0, Math.floor(Number(e.target.value) || 0)))
              )
            }
          />
        </Row>
        <Row
          label={t("settings.ttl")}
          desc={t("settings.ttl.desc")}
          disabled={!settings.privacy_protection}
        >
          <button
            className={`switch ${settings.ttl_enabled ? "on" : ""}`}
            disabled={!settings.privacy_protection}
            onClick={() => update("ttl_enabled", !settings.ttl_enabled)}
          />
        </Row>
        <Row
          label={t("settings.ttlHours")}
          desc={t("settings.ttlHours.desc")}
          disabled={!settings.privacy_protection || !settings.ttl_enabled}
        >
          <select
            value={settings.ttl_hours}
            disabled={!settings.privacy_protection || !settings.ttl_enabled}
            onChange={(e) => update("ttl_hours", Number(e.target.value))}
          >
            <option value={1}>1 {t("settings.ttlUnit")}</option>
            <option value={6}>6 {t("settings.ttlUnit")}</option>
            <option value={12}>12 {t("settings.ttlUnit")}</option>
            <option value={24}>24 {t("settings.ttlUnit")}</option>
            <option value={72}>72 {t("settings.ttlUnit")}</option>
            <option value={168}>168 {t("settings.ttlUnit")}</option>
            <option value={720}>720 {t("settings.ttlUnit")}</option>
          </select>
        </Row>
        <Row label={t("settings.maskEmailDomain")} desc={t("settings.maskEmailDomain.desc")} disabled={!settings.privacy_protection}>
          <button
            className={`switch ${settings.mask_email_domain ? "on" : ""}`}
            disabled={!settings.privacy_protection}
            onClick={() => update("mask_email_domain", !settings.mask_email_domain)}
          />
        </Row>
        <Row label={t("settings.customMask")} desc={t("settings.customMask.desc")} disabled={!settings.privacy_protection}>
          <div className="ignore-list">
            <div className="ignore-list__row">
              <input
                className="ignore-list__input"
                value={customInput}
                placeholder={t("settings.policyRegexPlaceholder")}
                onChange={(e) => setCustomInput(e.target.value)}
                onKeyDown={(e) => {
                  if (e.nativeEvent.isComposing) return;
                  if (e.key === "Enter") addCustomPattern();
                }}
              />
              <button className="btn" onClick={addCustomPattern}>
                {t("action.add")}
              </button>
            </div>
            {settings.custom_mask_patterns.length > 0 && (
              <div className="ignore-list__chips">
                {settings.custom_mask_patterns.map((pat) => (
                  <span className="ignore-chip" key={pat}>
                    <span>{pat}</span>
                    <button onClick={() => removeCustomPattern(pat)}>
                      <X size={12} />
                    </button>
                  </span>
                ))}
              </div>
            )}
          </div>
        </Row>
      </Group>

      <Group title={t("settings.group.appearance")} hidden={hid("appearance")}>
        <Row label={t("settings.skin")}>
          <select
            value={SKINS.some((x) => x.value === settings.theme) ? settings.theme : "sticky"}
            onChange={(e) => update("theme", e.target.value)}
          >
            {SKINS.map((s) => (
              <option key={s.value} value={s.value}>
                {t(s.labelKey)}
              </option>
            ))}
          </select>
        </Row>
        <Row label={t("settings.themePacks")} desc={t("settings.themePacks.desc")}>
          <div className="theme-pack-list">
            {themePacks.length === 0 && <span className="settings-value">—</span>}
            {themePacks.map((p) => {
              const desc = p.description?.zh || p.description?.en || "";
              return (
                <div key={p.id} className="theme-pack-list__item">
                  <button
                    type="button"
                    className="theme-pack-list__name"
                    onClick={() => applyThemePack(p)}
                  >
                    <span className="theme-pack-list__title">{packName(p)}</span>
                    <span className="theme-pack-list__meta">
                      v{p.version}
                      {desc ? ` · ${desc}` : ""}
                    </span>
                  </button>
                  <button className="btn" onClick={() => doUninstallTheme(p.id)}>
                    {t("action.delete")}
                  </button>
                </div>
              );
            })}
            <button className="btn" onClick={doImportTheme}>
              {t("settings.themeImport")}
            </button>
          </div>
        </Row>
        {themeError && <div className="hotkey-error">{themeError}</div>}
        <Row label={t("settings.palette")}>
          <div className="palette-row">
            {PALETTES.map((p) => {
              const active = (settings.accent_palette || "default") === p.id;
              return (
                <button
                  key={p.id}
                  type="button"
                  title={t(p.labelKey)}
                  className={`palette-dot ${active ? "active" : ""}`}
                  style={{ background: p.color, color: foregroundOn(p.color) }}
                  onClick={() => update("accent_palette", p.id)}
                >
                  {active ? "✓" : ""}
                </button>
              );
            })}
            <label
              className={`palette-dot palette-custom ${
                settings.accent_palette.startsWith("custom:") ? "active" : ""
              }`}
              title={t("settings.palette.custom")}
            >
              <input
                type="color"
                value={resolvePaletteColor(settings.accent_palette) ?? "#5b8cff"}
                onChange={(e) => update("accent_palette", `custom:${e.target.value}`)}
              />
              <span>{t("settings.palette.custom")}</span>
            </label>
          </div>
        </Row>
        <Row label={t("settings.colorMode")}>
          <select
            value={settings.color_mode}
            onChange={(e) => update("color_mode", e.target.value)}
          >
            <option value="auto">{t("settings.mode.auto")}</option>
            <option value="light">{t("settings.mode.light")}</option>
            <option value="dark">{t("settings.mode.dark")}</option>
          </select>
        </Row>
        <Row label={t("settings.appBorder")} desc={t("settings.appBorder.desc")}>
          <button
            className={`switch ${settings.show_app_border ? "on" : ""}`}
            onClick={() => update("show_app_border", !settings.show_app_border)}
          />
        </Row>
        <Row label={t("settings.bgOpacity")} desc={`${Math.round((settings.background_opacity || 0.72) * 100)}%`}>
          <input
            type="range"
            min={0.3}
            max={1}
            step={0.01}
            value={settings.background_opacity || 0.72}
            onChange={(e) => update("background_opacity", Number(e.target.value))}
          />
        </Row>
        <Row label={t("settings.customBg")} desc={t("settings.customBg.desc")}>
          <div className="bg-picker">
            <button className="btn" onClick={pickBackground}>
              <ImagePlus size={14} /> {t("action.chooseImage")}
            </button>
            {settings.custom_background && (
              <button className="btn btn--danger" onClick={clearBackground} title={t("common.clear")}>
                <Trash2 size={14} /> {t("common.clear")}
              </button>
            )}
            {settings.custom_background && (
              <img
                className="bg-picker__preview"
                src={convertFileSrc(settings.custom_background)}
                alt=""
              />
            )}
          </div>
        </Row>
        <Row
          label={t("settings.bgImageOpacity")}
          desc={`${Math.round((settings.background_image_opacity ?? 0.5) * 100)}%`}
        >
          <input
            type="range"
            min={0}
            max={1}
            step={0.01}
            disabled={!settings.custom_background}
            value={settings.background_image_opacity ?? 0.5}
            onChange={(e) => update("background_image_opacity", Number(e.target.value))}
          />
        </Row>
        <Row label={t("settings.compact")} desc={t("settings.compact.desc")}>
          <button
            className={`switch ${settings.compact_mode ? "on" : ""}`}
            onClick={() => update("compact_mode", !settings.compact_mode)}
          />
        </Row>
        <Row label={t("settings.fontSize")}>
          <select
            value={settings.font_size}
            onChange={(e) => update("font_size", Number(e.target.value))}
          >
            <option value={0}>{t("settings.font.small")}</option>
            <option value={1}>{t("settings.font.medium")}</option>
            <option value={2}>{t("settings.font.large")}</option>
          </select>
        </Row>
        <Row label={t("settings.splitView")} desc={t("settings.splitView.desc")}>
          <button
            className={`switch ${settings.split_view ? "on" : ""}`}
            onClick={() => update("split_view", !settings.split_view)}
          />
        </Row>
        <Row label={t("settings.clickCopy")} desc={t("settings.clickCopy.desc")}>
          <button
            className={`switch ${settings.click_copy_only ? "on" : ""}`}
            onClick={() => update("click_copy_only", !settings.click_copy_only)}
          />
        </Row>
        <Row label={t("settings.clickPasteMode")} desc={t("settings.clickPasteMode.desc")}>
          <select
            value={settings.click_paste_mode}
            onChange={(e) => update("click_paste_mode", e.target.value)}
          >
            <option value="left_rich">{t("settings.clickPasteMode.rich")}</option>
            <option value="left_plain">{t("settings.clickPasteMode.plain")}</option>
          </select>
        </Row>
        <Row label={t("settings.showSearch")} desc={t("settings.showSearch.desc")}>
          <button
            className={`switch ${settings.show_search ? "on" : ""}`}
            onClick={() => update("show_search", !settings.show_search)}
          />
        </Row>
        <Row label={t("settings.showTags")} desc={t("settings.showTags.desc")}>
          <button
            className={`switch ${settings.show_tags ? "on" : ""}`}
            onClick={() => update("show_tags", !settings.show_tags)}
          />
        </Row>
        <Row label={t("settings.showTime")} desc={t("settings.showTime.desc")}>
          <button
            className={`switch ${settings.show_time ? "on" : ""}`}
            onClick={() => update("show_time", !settings.show_time)}
          />
        </Row>
        <Row label={t("settings.showType")} desc={t("settings.showType.desc")}>
          <button
            className={`switch ${settings.show_type ? "on" : ""}`}
            onClick={() => update("show_type", !settings.show_type)}
          />
        </Row>
        <Row label={t("settings.showThumbnail")} desc={t("settings.showThumbnail.desc")}>
          <button
            className={`switch ${settings.show_thumbnail ? "on" : ""}`}
            onClick={() => update("show_thumbnail", !settings.show_thumbnail)}
          />
        </Row>
        <Row label={t("settings.sourceIcon")} desc={t("settings.sourceIcon.desc")}>
          <button
            className={`switch ${settings.show_source_app_icon ? "on" : ""}`}
            onClick={() => update("show_source_app_icon", !settings.show_source_app_icon)}
          />
        </Row>
        <Row
          label={t("settings.actionsSelectedOnly")}
          desc={t("settings.actionsSelectedOnly.desc")}
        >
          <button
            className={`switch ${settings.hide_unselected_actions ? "on" : ""}`}
            onClick={() => update("hide_unselected_actions", !settings.hide_unselected_actions)}
          />
        </Row>
        <Row label={t("settings.showScrollTop")} desc={t("settings.showScrollTop.desc")}>
          <button
            className={`switch ${settings.show_scroll_top_button ? "on" : ""}`}
            onClick={() => update("show_scroll_top_button", !settings.show_scroll_top_button)}
          />
        </Row>
        <Row label={t("settings.keepPanelOpen")} desc={t("settings.keepPanelOpen.desc")}>
          <button
            className={`switch ${settings.keep_panel_open ? "on" : ""}`}
            onClick={() => update("keep_panel_open", !settings.keep_panel_open)}
          />
        </Row>
        <Row label={t("settings.tagSize")}>
          <select
            value={settings.tag_size}
            onChange={(e) => update("tag_size", Number(e.target.value))}
          >
            <option value={0}>{t("settings.font.small")}</option>
            <option value={1}>{t("settings.font.medium")}</option>
            <option value={2}>{t("settings.font.large")}</option>
          </select>
        </Row>
      </Group>

      <Group title={t("settings.group.hotkey")} hidden={hid("hotkey")}>
        {HOTKEY_FIELDS.map((f) => (
          <Row key={f.key} label={t(f.labelKey)}>
            <div className="hotkey-row">
              <HotkeyRecorder
                value={settings[f.key]}
                recording={recording === f.key}
                onStart={() => startRecord(f.key)}
                onCapture={capture(f.key)}
              />
              {failedFields.has(f.key) && (
                <div className="hotkey-error">{t("settings.hotkeyFailed")}</div>
              )}
            </div>
          </Row>
        ))}
        <Row label={t("settings.takeoverWinV")} desc={t("settings.takeoverWinV.desc")}>
          <button
            className={`switch ${settings.takeover_win_v ? "on" : ""}`}
            onClick={() => update("takeover_win_v", !settings.takeover_win_v)}
          />
        </Row>
        <Row label={t("settings.clipHistory")} desc={t("settings.clipHistory.desc")}>
          <button
            className={`switch ${clipHistory?.historyEnabled ? "on" : ""}`}
            onClick={() => doToggleClipHistory(!(clipHistory?.historyEnabled ?? true))}
          />
        </Row>
        <Row label={t("settings.restartExplorer")} desc={t("settings.restartExplorer.desc")}>
          <button className="btn" onClick={doRestartExplorer}>
            {t("settings.restartExplorerBtn")}
          </button>
        </Row>
        {hotkeyError && <div className="hotkey-error">{hotkeyError}</div>}
        {sysError && <div className="hotkey-error">{sysError}</div>}
      </Group>

      <Group title={t("settings.group.lan")} hidden={hid("lan")}>
        <Row label={t("settings.lanEnabled")} desc={t("settings.lanEnabled.desc")}>
          <button
            className={`switch ${settings.lan_enabled ? "on" : ""}`}
            onClick={() => toggleLan(!settings.lan_enabled)}
          />
        </Row>
        <div className="lan-status-card" data-on={settings.lan_enabled ? "1" : "0"}>
          <span className="lan-status-card__dot" />
          <span className="lan-status-card__label">
            {settings.lan_enabled ? t("settings.lan.running") : t("settings.lan.stopped")}
          </span>
          <span className="lan-status-card__addr">
            {lanStatus?.enabled
              ? `${lanStatus.ip || "—"}:${lanStatus.port}`
              : `${t("settings.lanPort")} ${settings.lan_port}`}
          </span>
          {settings.lan_enabled && (
            <span className="lan-status-card__online">
              {t("settings.lan.onlineCount").replace(
                "{n}",
                String(lanStatus?.online ?? 0)
              )}
            </span>
          )}
          <div className="lan-status-card__actions">
            <button
              className="btn"
              onClick={() => {
                if (lanWebUrl) {
                  void api.copyText(lanWebUrl);
                  setLanHint(t("settings.lan.copied"));
                }
              }}
              disabled={!lanWebUrl}
            >
              {t("settings.lan.copyAddr")}
            </button>
            <button
              className="btn"
              onClick={() => {
                if (lanWebUrl) void api.openExternalUrl(lanWebUrl);
              }}
              disabled={!lanWebUrl}
            >
              {t("settings.lan.openPage")}
            </button>
            <button className="btn" onClick={() => setLanQrOpen((v) => !v)}>
              {lanQrOpen ? t("settings.lan.qrHide") : t("settings.lan.qrShow")}
            </button>
          </div>
        </div>
        {lanQrOpen && (
          <div className="lan-qr-wrap">
            <ConfigQrBlock
              value={lanWebQrValue}
              ready={!!lanWebQrValue}
              title={t("settings.qr.lanWebTitle")}
              hint={t("settings.qr.lanHint")}
              emptyHint={t("settings.lanWeb.desc")}
              revealLabel={t("settings.qr.reveal")}
              revealHint={t("settings.qr.lanWebReveal")}
            />
          </div>
        )}
        <Row label={t("settings.lanWeb")} desc={t("settings.lanWeb.desc")}>
          <div className="ignore-list__row">
            <span className="settings-value settings-value--ellipsis">
              {lanWebUrl || "—"}
            </span>
            <button className="btn" onClick={() => setLanWebOpen((v) => !v)}>
              {lanWebOpen ? t("settings.lan.collapse") : t("settings.lan.expand")}
            </button>
          </div>
        </Row>
        {(lanWebOpen || searching) && (
          <>
        <Row label={t("settings.lanLocalAddrs")}>
          <span className="settings-value">
            {lanAddrs.length > 0 ? lanAddrs.join(" · ") : "—"}
          </span>
        </Row>
        <Row label={t("settings.lanPeers")} desc={t("settings.lanPeers.desc")}>
          <div className="lan-peer-block">
            {lanPeers.length === 0 && lanDevices.length === 0 ? (
              <span className="settings-value">{t("settings.lan.noDevices")}</span>
            ) : (
              <div className="lan-device-list">
                {lanPeers.map((p) => (
                  <div key={`peer-${p.id}`} className="lan-device-list__item">
                    <span className="lan-device-list__dot" data-on="1" />
                    <span className="lan-device-list__name" title={p.name}>
                      {p.name}
                      {p.version ? ` · v${p.version}` : ""}
                    </span>
                    <span className="lan-device-list__meta">{p.host}</span>
                    <span className="lan-device-list__badge">
                      {t("settings.lan.deviceOnline")}
                    </span>
                    <button
                      className="btn"
                      onClick={() => pairWithPeer(p)}
                      disabled={lanPairBusy === p.id}
                    >
                      {lanPairBusy === p.id
                        ? t("settings.lanPairBusy")
                        : t("settings.lanPair")}
                    </button>
                  </div>
                ))}
                {lanDevices
                  .filter((d) => !lanPeers.some((p) => p.id === d.id))
                  .map((d) => (
                    <div key={`dev-${d.id}`} className="lan-device-list__item">
                      <span className="lan-device-list__dot" data-on="0" />
                      <span className="lan-device-list__name" title={d.name}>
                        {d.name}
                      </span>
                      <span className="lan-device-list__meta">
                        {formatRelative(d.lastSeen, lang)}
                      </span>
                      <span className="lan-device-list__badge">
                        {t("settings.lan.deviceKnown")}
                      </span>
                    </div>
                  ))}
              </div>
            )}
            {lanPairMsg ? <div className="settings-hint">{lanPairMsg}</div> : null}
          </div>
        </Row>
          </>
        )}
        <Row label={t("settings.lanPort")} desc={t("settings.lan.portHint")}>
          <input
            type="number"
            min={1}
            max={65535}
            className="number-input"
            value={settings.lan_port}
            onChange={(e) =>
              update(
                "lan_port",
                Math.min(65535, Math.max(1, Math.floor(Number(e.target.value) || 12345)))
              )
            }
          />
        </Row>
        <Row label={t("settings.lanRecv")} desc={t("settings.lanRecv.desc")}>
          <button className="btn" onClick={() => setLanRecvOpen((v) => !v)}>
            {lanRecvOpen ? t("settings.lan.collapse") : t("settings.lan.expand")}
          </button>
        </Row>
        {(lanRecvOpen || searching) && (
          <>
        <Row label={t("settings.lanSaveDir")} desc={t("settings.lanSaveDir.desc")}>
          <div className="ignore-list__row">
            <input
              className="ignore-list__input"
              value={settings.lan_save_dir}
              placeholder={t("settings.lanSaveDirPlaceholder")}
              onChange={(e) => update("lan_save_dir", e.target.value)}
            />
            <button className="btn" onClick={chooseLanDir}>
              {t("settings.lan.pickFolder")}
            </button>
            <button className="btn" onClick={openLanFolder}>
              {t("settings.lanOpenFolder")}
            </button>
          </div>
        </Row>
        <Row label={t("settings.lanNotify")} desc={t("settings.lanNotify.desc")}>
          <button
            className={`switch ${settings.lan_notify ? "on" : ""}`}
            onClick={() => update("lan_notify", !settings.lan_notify)}
          />
        </Row>
        <Row label={t("settings.lanAutoClose")} desc={t("settings.lanAutoClose.desc")}>
          <button
            className={`switch ${settings.lan_auto_close ? "on" : ""}`}
            onClick={() => update("lan_auto_close", !settings.lan_auto_close)}
          />
        </Row>
        <Row label={t("settings.lanAutoCopy")} desc={t("settings.lanAutoCopy.desc")}>
          <button
            className={`switch ${settings.lan_auto_copy ? "on" : ""}`}
            onClick={() => update("lan_auto_copy", !settings.lan_auto_copy)}
          />
        </Row>
        <Row label={t("settings.lanAutoOpen")} desc={t("settings.lanAutoOpen.desc")}>
          <button
            className={`switch ${settings.lan_auto_open ? "on" : ""}`}
            onClick={() => update("lan_auto_open", !settings.lan_auto_open)}
          />
        </Row>
          </>
        )}
        <Row label={t("settings.lan.advanced")} desc={t("settings.lanToken.desc")}>
          <button className="btn" onClick={() => setLanAdvanced((v) => !v)}>
            {lanAdvanced ? t("settings.lan.collapse") : t("settings.lan.expand")}
          </button>
        </Row>
        {(lanAdvanced || searching) && (
          <>
            <Row label={t("settings.lanTarget")} desc={t("settings.lanTarget.desc")}>
              <input
                className="ignore-list__input"
                value={settings.lan_target}
                placeholder={t("settings.lanTargetPlaceholder")}
                onChange={(e) => update("lan_target", e.target.value)}
              />
            </Row>
            <Row
              label={t("settings.lanTargetToken")}
              desc={t("settings.lanTargetToken.desc")}
            >
              <input
                className="ignore-list__input"
                value={settings.lan_target_token}
                placeholder="••••••••"
                onChange={(e) => update("lan_target_token", e.target.value)}
              />
            </Row>
            <Row label={t("settings.lanToken")} desc={t("settings.lanToken.desc")}>
              <div className="ignore-list__row">
                <span className="settings-value settings-value--ellipsis">
                  {lanStatus?.token || "—"}
                </span>
                <button
                  className="btn"
                  onClick={copyLanToken}
                  disabled={!lanStatus?.token}
                >
                  {t("settings.lanCopyToken")}
                </button>
                <button className="btn" onClick={openPairWindow}>
                  {t("settings.lanPairOpen")}
                </button>
              </div>
              <div className="settings-hint">{t("settings.lanPairOpenDesc")}</div>
            </Row>
            <Row label="">
              <ConfigQrBlock
                value={qrText(lanQr)}
                ready={lanQrReady(lanQr)}
                title={t("settings.qr.lanTitle")}
                hint={t("settings.qr.lanHint")}
                emptyHint={t("settings.qr.lanEmpty")}
                revealLabel={t("settings.qr.reveal")}
                revealHint={t("settings.qr.revealHint")}
              />
            </Row>
          </>
        )}
        <Row label={t("settings.lanSend")}>
          <div className="ignore-list__row">
            <input
              className="ignore-list__input"
              value={lanSend}
              placeholder={t("settings.lanSendPlaceholder")}
              onChange={(e) => setLanSend(e.target.value)}
              onKeyDown={(e) => {
                if (e.nativeEvent.isComposing) return;
                if (e.key === "Enter") doLanSend();
              }}
            />
            <button className="btn" disabled={!lanSend.trim()} onClick={doLanSend}>
              {t("settings.lanSendBtn")}
            </button>
          </div>
        </Row>
        {lanMsgList.length > 0 && (
          <Row label={t("settings.lanHistory")}>
            <div className="lan-history-head">
              <span className="settings-hint">
                {lanMsgList.length} · {t("settings.lanHistory")}
              </span>
              <button className="btn" onClick={clearLanHistory}>
                {t("settings.lan.clearHistory")}
              </button>
            </div>
            <div className="lan-chat" ref={lanChatRef}>
              {lanMsgList.slice(-30).map((m) => {
                const Icon = LAN_MSG_ICON[m.msgType] ?? MessageSquare;
                const out = m.direction === "out";
                const fileBase = m.filePath
                  ? m.filePath.split(/[\\/]/).pop() ?? m.content
                  : "";
                const body = fileBase || m.content;
                return (
                  <div
                    key={m.id}
                    className={`lan-chat__bubble ${out ? "out" : "in"}`}
                  >
                    <div className="lan-chat__msg">
                      <Icon size={13} className="lan-chat__icon" />
                      <span className="lan-chat__content">{body}</span>
                    </div>
                    <span className="lan-chat__meta">
                      {out ? t("settings.lanOut") : t("settings.lanIn")}
                      {" · "}
                      {m.senderName}
                      {" · "}
                      {formatRelative(m.timestamp, lang)}
                    </span>
                  </div>
                );
              })}
            </div>
          </Row>
        )}
        {lanHint && <div className="settings-hint">{lanHint}</div>}
        {lanError && <div className="hotkey-error">{lanError}</div>}
      </Group>

      <Group title={t("settings.group.security")} hidden={hid("security")}>
        <Row
          label={t("settings.encStatus")}
          desc={
            encStatus?.enabled
              ? encStatus.unlocked
                ? t("settings.encUnlocked")
                : t("settings.encLocked")
              : t("settings.encOff")
          }
        >
          <span className="settings-value">
            {encStatus?.enabled ? t("settings.encOn") : t("settings.encOff")}
          </span>
        </Row>

        <Row label={t("settings.entryEnc")} desc={t("settings.entryEnc.desc")}>
          <button
            className={`switch ${settings.encrypt_enabled ? "on" : ""}`}
            onClick={() => update("encrypt_enabled", !settings.encrypt_enabled)}
          />
        </Row>

        {!encStatus?.enabled && (
          <>
            <Row label={t("settings.encPw")}>
              <input
                type="password"
                className="ignore-list__input"
                value={encPw}
                onChange={(e) => setEncPw(e.target.value)}
              />
            </Row>
            <Row label={t("settings.encPw2")}>
              <input
                type="password"
                className="ignore-list__input"
                value={encPw2}
                onChange={(e) => setEncPw2(e.target.value)}
              />
            </Row>
            <Row label={t("settings.encSetup")}>
              <button className="btn" disabled={encBusy} onClick={doSetupEnc}>
                {t("settings.encSetupBtn")}
              </button>
            </Row>
          </>
        )}

        {encStatus?.enabled && !encStatus.unlocked && (
          <>
            <Row label={t("settings.encPw")}>
              <input
                type="password"
                className="ignore-list__input"
                value={encPw}
                onChange={(e) => setEncPw(e.target.value)}
                onKeyDown={(e) => {
                  if (e.nativeEvent.isComposing) return;
                  if (e.key === "Enter") doUnlockEnc();
                }}
              />
            </Row>
            <Row label={t("settings.encUnlock")}>
              <button className="btn" disabled={encBusy} onClick={doUnlockEnc}>
                {t("settings.encUnlockBtn")}
              </button>
            </Row>
          </>
        )}

        {encStatus?.enabled && encStatus.unlocked && (
          <>
            <Row label={t("settings.encOldPw")}>
              <input
                type="password"
                className="ignore-list__input"
                value={encOldPw}
                onChange={(e) => setEncOldPw(e.target.value)}
              />
            </Row>
            <Row label={t("settings.encPw")}>
              <input
                type="password"
                className="ignore-list__input"
                value={encPw}
                onChange={(e) => setEncPw(e.target.value)}
              />
            </Row>
            <Row label={t("settings.encPw2")}>
              <input
                type="password"
                className="ignore-list__input"
                value={encPw2}
                onChange={(e) => setEncPw2(e.target.value)}
              />
            </Row>
            <Row label={t("settings.encChange")}>
              <button className="btn" disabled={encBusy} onClick={doChangeEnc}>
                {t("settings.encChangeBtn")}
              </button>
              <button className="btn" disabled={encBusy} onClick={doLockEnc}>
                {t("settings.encLockBtn")}
              </button>
            </Row>
            <Row label={t("settings.encReset")} desc={t("settings.encReset.desc")}>
              <button className="btn btn--danger" disabled={encBusy} onClick={doResetEnc}>
                {t("settings.encResetBtn")}
              </button>
            </Row>
          </>
        )}

        {encError && <div className="hotkey-error">{encError}</div>}
      </Group>

      <Group title={t("settings.group.about")} hidden={hid("about")}>
        <Row label={t("settings.currentVersion")}>
          <span className="settings-value">
            {updateStatus?.currentVersion ?? pkg.version}
          </span>
        </Row>
        <Row label={t("settings.versions")} desc={t("settings.versions.desc")}>
          <button className="btn" onClick={() => setVersionsOpen((v) => !v)}>
            {versionsOpen
              ? t("settings.versions.collapse")
              : t("settings.versions.show").replace("{n}", String(VERSION_HISTORY.length))}
          </button>
        </Row>
        {versionsOpen && (
          <div className="version-log">
            {VERSION_HISTORY.map((e) => (
              <div
                key={e.v}
                className={`version-item${
                  e.v === (updateStatus?.currentVersion ?? pkg.version) ? " version-item--current" : ""
                }`}
              >
                <span className="version-item__v">v{e.v}</span>
                <span className={`version-item__kind version-item__kind--${VERSION_KIND_CLASS[e.kind]}`}>
                  {e.kind}
                </span>
                <span className="version-item__note">{e.note}</span>
                <span className="version-item__date">{e.date}</span>
              </div>
            ))}
          </div>
        )}
        <Row label={t("settings.updateStatus")}>
          <span
            className={`settings-value ${
              updateStatus?.status === "available"
                ? "is-new"
                : updateStatus?.status === "failed"
                  ? "is-error"
                  : ""
            }`}
          >
            {updateChecking
              ? t("settings.checkingUpdate")
              : updatePhase === "downloading"
                ? t("settings.updateDownloading").replace("{p}", String(downloadPercent()))
                : updatePhase === "ready"
                  ? t("settings.updateDownloadReady")
                  : updateStatus?.status === "available"
                    ? t("settings.updateAvailable").replace("{v}", updateStatus.latestVersion)
                    : updateStatus?.status === "failed"
                      ? updateErrorText(updateError || updateStatus.note)
                      : updateStatus?.configured
                        ? t("settings.updateLatest")
                        : "—"}
          </span>
        </Row>
        {updatePhase === "downloading" && updateProgress && (
          <Row label={t("settings.updateDownloadInstall")}>
            <div className="update-progress">
              <div
                className="update-progress-bar"
                style={{ width: `${downloadPercent()}%` }}
              />
            </div>
          </Row>
        )}
        {updateStatus?.status === "available" && updatePhase !== "ready" && (
          <Row label={t("settings.updateDownloadInstall")}>
            <button
              className="btn"
              disabled={updateBusy || updateChecking}
              onClick={startDownload}
            >
              {updateBusy
                ? t("settings.updateDownloading").replace("{p}", String(downloadPercent()))
                : t("settings.updateDownloadInstall")}
            </button>
          </Row>
        )}
        {updatePhase === "ready" && (
          <Row label={t("settings.updateDownloadReady")}>
            <span className="settings-value">{t("settings.updateInstallRestart")}</span>
          </Row>
        )}
        {updateStatus?.status === "failed" && (
          <Row label={t("settings.updateRetry")}>
            <button
              className="btn"
              disabled={updateChecking}
              onClick={refreshUpdate}
            >
              {t("settings.updateRetry")}
            </button>
          </Row>
        )}
        <Row label={t("settings.updateOpenRelease")}>
          <button className="btn" onClick={openRelease}>
            {t("settings.updateOpenRelease")}
          </button>
        </Row>
        <Row label={t("settings.updateChannel")}>
          <select
            value={settings.update_channel}
            onChange={(e) => {
              void update("update_channel", e.target.value).then(() => {
                if (!updateChecking) refreshUpdate();
              });
            }}
          >
            <option value="stable">{t("settings.channel.stable")}</option>
            <option value="beta">{t("settings.channel.beta")}</option>
          </select>
        </Row>
        <Row label={t("settings.autoUpdateCheck")} desc={t("settings.autoUpdateCheck.desc")}>
          <button
            className={`switch ${settings.auto_update_check ? "on" : ""}`}
            onClick={() => update("auto_update_check", !settings.auto_update_check)}
          />
        </Row>
        <Row
          label={t("settings.autoDownloadUpdate")}
          desc={t("settings.autoDownloadUpdate.desc")}
          disabled={!settings.auto_update_check}
        >
          <button
            className={`switch ${settings.auto_download_update ? "on" : ""}`}
            disabled={!settings.auto_update_check}
            onClick={() => update("auto_download_update", !settings.auto_download_update)}
          />
        </Row>
        <div className="settings-source-note">{t("settings.updateSource.desc")}</div>
        <Row label={t("settings.checkUpdate")}>
          <button className="btn" disabled={updateChecking || updateBusy} onClick={refreshUpdate}>
            {t("settings.checkUpdate")}
          </button>
        </Row>
      </Group>

      <Group title={t("import.title")} hidden={hid("import")}>
        <Row label={t("import.chooseFile")} desc={t("import.desc")}>
          <div className="override-actions">
            <button
              className="btn"
              disabled={importing}
              onClick={() => doImport("ditto")}
            >
              {t("import.openDitto")}
            </button>
            <button
              className="btn"
              disabled={importing}
              onClick={() => doImport("maccy")}
            >
              {t("import.openMaccy")}
            </button>
          </div>
        </Row>
        {importing && <div className="ignore-list__hint">{t("import.importing")}</div>}
        {importing && importProgress && (
          <div className="import-progress">
            <div className="import-progress__track">
              <div
                className="import-progress__bar"
                style={{
                  width: `${importProgress.total > 0 ? Math.round((importProgress.done / importProgress.total) * 100) : 0}%`,
                }}
              />
            </div>
            <span>
              {t("import.progress")
                .replace("{done}", String(importProgress.done))
                .replace("{total}", String(importProgress.total))}
            </span>
          </div>
        )}
        {importResult && (
          <div className="import-report">
            <div className="import-report__source">
              {t("import.sourceLabel")}:{" "}
              {importResult.source === "ditto"
                ? "Ditto"
                : importResult.source === "maccy"
                  ? "Maccy"
                  : importResult.source}
            </div>
            <div className="import-report__stats">
              <span className="import-stat import-stat--ok">
                {t("import.imported").replace("{n}", String(importResult.imported))}
              </span>
              <span className="import-stat">
                {t("import.dup").replace("{n}", String(importResult.skippedDup))}
              </span>
              <span className="import-stat">
                {t("import.empty").replace("{n}", String(importResult.skippedEmpty))}
              </span>
              {importResult.skippedFailed > 0 && (
                <span className="import-stat import-stat--fail">
                  {t("import.failedCount").replace("{n}", String(importResult.skippedFailed))}
                </span>
              )}
            </div>
          </div>
        )}
        {importError && (
          <div className="hotkey-error">
            {t("import.failed").replace("{e}", importError)}
          </div>
        )}
      </Group>

      <Group title={t("backup.title")} hidden={hid("backup")}>
        <Row label={t("backup.export")} desc={t("backup.export.desc")}>
          <div className="override-actions">
            <button className="btn" disabled={backupBusy} onClick={doExportSettings}>
              {t("backup.toFile")}
            </button>
            <button className="btn" disabled={backupBusy} onClick={doCopySettings}>
              {t("backup.copy")}
            </button>
          </div>
        </Row>
        <Row label={t("backup.import")} desc={t("backup.import.desc")}>
          <button className="btn" disabled={backupBusy} onClick={doImportSettings}>
            {t("backup.fromFile")}
          </button>
        </Row>
        <Row label={t("backup.dataBackup")} desc={t("backup.dataBackup.desc")}>
          <div className="override-actions">
            <button className="btn" disabled={backupDataBusy} onClick={doExportBackup}>
              {t("backup.dataExport")}
            </button>
            <button className="btn" disabled={backupDataBusy} onClick={doImportBackup}>
              {t("backup.dataImport")}
            </button>
          </div>
        </Row>
        {backupDataResult && (
          <div className="import-report">
            <div className="import-report__stats">
              <span className="import-stat import-stat--ok">
                {t("backup.dataImported").replace("{n}", String(backupDataResult.imported))}
              </span>
              <span className="import-stat">
                {t("backup.dataDup").replace("{n}", String(backupDataResult.skippedDup))}
              </span>
              {backupDataResult.skippedFailed > 0 && (
                <span className="import-stat import-stat--fail">
                  {t("backup.dataFailed").replace("{n}", String(backupDataResult.skippedFailed))}
                </span>
              )}
            </div>
          </div>
        )}
        {backupDataError && (
          <div className="hotkey-error">
            {t("backup.dataFailedMsg").replace("{e}", backupDataError)}
          </div>
        )}
        <Row label={t("backup.autoEnabled")} desc={t("backup.autoEnabled.desc")}>
          <button
            className={`switch ${settings.auto_backup_enabled ? "on" : ""}`}
            onClick={() => update("auto_backup_enabled", !settings.auto_backup_enabled)}
          />
        </Row>
        <Row label={t("backup.autoInterval")} desc={t("backup.autoInterval.desc")}>
          <input
            type="number"
            min={1}
            max={720}
            step={1}
            className="number-input"
            value={settings.auto_backup_interval_hours}
            onChange={(e) =>
              update(
                "auto_backup_interval_hours",
                Math.min(720, Math.max(1, Number(e.target.value) || 1))
              )
            }
          />
        </Row>
        <Row label={t("backup.autoKeep")} desc={t("backup.autoKeep.desc")}>
          <input
            type="number"
            min={1}
            max={60}
            step={1}
            className="number-input"
            value={settings.auto_backup_keep}
            onChange={(e) =>
              update("auto_backup_keep", Math.min(60, Math.max(1, Number(e.target.value) || 1)))
            }
          />
        </Row>
        <Row
          label={t("backup.autoNow")}
          desc={settings.auto_backup_dir || t("backup.autoDir.desc")}
        >
          <div className="override-actions">
            <button className="btn" onClick={doPickAutoDir}>
              {t("backup.autoPick")}
            </button>
            {settings.auto_backup_dir && (
              <button className="btn" onClick={() => update("auto_backup_dir", "")}>
                {t("backup.autoReset")}
              </button>
            )}
            <button
              className="btn"
              onClick={() => {
                void api.autoBackupOpenDir().catch(() => {});
              }}
            >
              {t("backup.openDataDirBtn")}
            </button>
            <button className="btn" disabled={autoBusy} onClick={doAutoBackupNow}>
              {t("backup.autoNow")}
            </button>
          </div>
        </Row>
        {autoMsg && <div className="ignore-list__hint">{autoMsg}</div>}
        <Row label={t("backup.openDataDir")} desc={t("backup.openDataDir.desc")}>
          <button className="btn" onClick={doOpenDataFolder}>
            {t("backup.openDataDirBtn")}
          </button>
        </Row>
        <Row label={t("backup.cleanCache")} desc={t("backup.cleanCache.desc")}>
          <button className="btn" disabled={cacheBusy} onClick={doCleanupCache}>
            {t("backup.cleanCacheBtn")}
          </button>
        </Row>
        <Row label={t("backup.resetSettings")} desc={t("backup.resetSettings.desc")}>
          <button
            className="btn btn--danger"
            disabled={resetBusy}
            onClick={() => setConfirmReset(true)}
          >
            {t("backup.resetSettingsBtn")}
          </button>
        </Row>
        {backupMsg && <div className="ignore-list__hint">{backupMsg}</div>}
        {cacheMsg && <div className="ignore-list__hint">{cacheMsg}</div>}
        {backupError && (
          <div className="hotkey-error">
            {t("backup.failed").replace("{e}", backupError)}
          </div>
        )}
      </Group>
      <ConfirmDialog
        open={confirmReset}
        title={t("backup.resetSettings")}
        message={t("backup.resetSettings.confirmMsg")}
        confirmText={t("backup.resetSettingsBtn")}
        danger
        onConfirm={doResetSettings}
        onCancel={() => setConfirmReset(false)}
      />
      </div>
    </div>
    </SettingsSearchCtx.Provider>
  );
}
