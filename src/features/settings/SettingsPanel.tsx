import { useEffect, useState } from "react";
import { X, ImagePlus, Trash2, Plus } from "lucide-react";
import { open } from "@tauri-apps/plugin-dialog";
import { convertFileSrc } from "@tauri-apps/api/core";
import type { Settings, AppCleanupPolicy, UpdateStatus } from "../../shared/types";
import { api } from "../../shared/ipc";
import { useT } from "../../shared/i18n";

function Row({
  label,
  desc,
  children,
}: {
  label: string;
  desc?: string;
  children: React.ReactNode;
}) {
  return (
    <div className="settings-row">
      <div className="settings-row__text">
        <div className="settings-row__label">{label}</div>
        {desc && <div className="settings-row__desc">{desc}</div>}
      </div>
      {children}
    </div>
  );
}

function Group({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <div className="settings-group">
      <div className="settings-group__title">{title}</div>
      {children}
    </div>
  );
}

const SKINS = [
  { value: "glass", label: "琉璃蓝紫" },
  { value: "paper", label: "纸张暖白" },
  { value: "note", label: "便签暖黄" },
  { value: "retro", label: "复古暖棕" },
  { value: "terminal", label: "终端墨绿" },
  { value: "ink", label: "水墨灰黑" },
];

const HOTKEY_FIELDS = [
  { key: "hotkey", label: "唤起主窗口" },
  { key: "sequential_hotkey", label: "顺序粘贴" },
  { key: "plain_paste_hotkey", label: "纯文本粘贴" },
  { key: "search_hotkey", label: "搜索" },
] as const;

const CONTENT_TYPES = [
  { value: "text", label: "文本" },
  { value: "link", label: "链接" },
  { value: "code", label: "代码" },
  { value: "image", label: "图片" },
  { value: "file", label: "文件" },
  { value: "video", label: "视频" },
  { value: "rich_text", label: "富文本" },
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
  return (
    <button
      type="button"
      className={`keycap recorder ${recording ? "recording" : ""}`}
      onClick={onStart}
      onKeyDown={onCapture}
      onBlur={onStart}
      title="点击后按下新的组合键"
    >
      {recording ? "按下组合键…" : value}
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
          title="启用此策略"
        />
        <select
          value={policy.action}
          onChange={(e) =>
            onChange({ action: e.target.value === "ignore" ? "ignore" : "clean" })
          }
        >
          <option value="ignore">不记录该应用</option>
          <option value="clean">记录并按规则脱敏</option>
        </select>
        <button className="btn btn--danger" onClick={onDelete} title="删除策略">
          <Trash2 size={13} />
        </button>
      </div>

      <div className="policy-card__row">
        <input
          className="ignore-list__input"
          value={policy.appName}
          placeholder="程序名 / 可执行名，如 微信 / chrome"
          onChange={(e) => onChange({ appName: e.target.value })}
        />
        <input
          className="ignore-list__input"
          value={policy.appPath}
          placeholder="进程全路径（可选）"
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
            {t.label}
          </label>
        ))}
      </div>

      {policy.action === "clean" && (
        <div className="ignore-list">
          <div className="ignore-list__row">
            <input
              className="ignore-list__input"
              value={ruleInput}
              placeholder="脱敏正则，如 工号\d+"
              onChange={(e) => setRuleInput(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") addRule();
              }}
            />
            <button className="btn" onClick={addRule}>
              <Plus size={13} /> 添加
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

export default function SettingsPanel() {
  const t = useT();
  const [settings, setSettings] = useState<Settings | null>(null);
  const [recording, setRecording] = useState<HotkeyField | null>(null);
  const [hotkeyError, setHotkeyError] = useState("");
  const [appInput, setAppInput] = useState("");
  const [customInput, setCustomInput] = useState("");
  const [updateStatus, setUpdateStatus] = useState<UpdateStatus | null>(null);

  useEffect(() => {
    api.getSettings().then(setSettings);
    api.getUpdateStatus().then(setUpdateStatus);
  }, []);

  if (!settings) return <div className="panel-loading">加载中…</div>;

  const applyTheme = (s: Settings) => {
    const skin = SKINS.some((x) => x.value === s.theme) ? s.theme : "glass";
    document.body.dataset.skin = skin;
    const alpha = Math.min(1, Math.max(0.3, s.background_opacity || 0.72));
    document.body.dataset.alpha = String(alpha);
    document.body.style.setProperty("--bg-alpha", String(alpha));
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
    if (s.custom_background && s.custom_background.trim() !== "") {
      document.body.style.setProperty(
        "--bg-image",
        `url("${convertFileSrc(s.custom_background)}")`
      );
    } else {
      document.body.style.removeProperty("--bg-image");
    }
  };

  const APPEARANCE_KEYS = [
    "theme",
    "color_mode",
    "background_opacity",
    "compact_mode",
    "font_size",
    "split_view",
    "custom_background",
  ];

  const update = <K extends keyof Settings>(key: K, value: Settings[K]) => {
    const next = { ...settings, [key]: value };
    setSettings(next);
    api.saveSettings(next);
    if (APPEARANCE_KEYS.includes(key as string)) {
      applyTheme(next);
    }
  };

  const conflictWith = (field: HotkeyField, accel: string) =>
    HOTKEY_FIELDS.some((f) => f.key !== field && settings[f.key] === accel);

  const refreshUpdate = () => {
    api.getUpdateStatus().then(setUpdateStatus);
  };

  const labelOf = (field: HotkeyField) =>
    HOTKEY_FIELDS.find((f) => f.key === field)?.label ?? "";

  const startRecord = (field: HotkeyField) => {
    setHotkeyError("");
    setRecording((cur) => (cur === field ? null : field));
  };

  const capture = (field: HotkeyField) => (e: React.KeyboardEvent) => {
    const accel = serializeHotkey(e);
    if (accel === null) return;
    setRecording(null);
    if (accel === "") {
      setHotkeyError("快捷键需要至少一个修饰键（Ctrl / Alt / Shift / Meta）");
      return;
    }
    if (conflictWith(field, accel)) {
      setHotkeyError(`与「${labelOf(field)}」之外的快捷键冲突`);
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
      "appCleanupPolicies",
      settings.appCleanupPolicies.map((p) =>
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
    update("appCleanupPolicies", [...settings.appCleanupPolicies, policy]);
  };

  const removePolicy = (id: string) => {
    update(
      "appCleanupPolicies",
      settings.appCleanupPolicies.filter((p) => p.id !== id)
    );
  };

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
      filters: [{ name: "图片", extensions: ["png", "jpg", "jpeg", "gif", "webp", "bmp"] }],
      multiple: false,
    });
    if (typeof selected === "string" && selected) {
      const path = await api.setBackground(selected);
      update("custom_background", path);
    }
  };

  const clearBackground = async () => {
    const path = await api.setBackground(null);
    update("custom_background", path);
  };

  const APP_TARGETS = [
    { type: "text", label: "文本 / 代码" },
    { type: "image", label: "图片" },
    { type: "video", label: "视频" },
    { type: "file", label: "文件" },
  ];

  const pickApp = async (type: string) => {
    const selected = await open({
      filters: [{ name: "程序", extensions: ["exe"] }],
      multiple: false,
    });
    if (typeof selected === "string" && selected) {
      update("app_overrides", { ...settings.app_overrides, [type]: selected });
    }
  };

  const clearApp = (type: string) => {
    const next = { ...settings.app_overrides };
    delete next[type];
    update("app_overrides", next);
  };

  const appNameOf = (p: string) =>
    p ? p.split(/[\\/]/).pop() ?? p : "";

  return (
    <div className="settings-panel">
      <Group title="常规设置">
        <Row label={t("settings.language")}>
          <select
            value={settings.language}
            onChange={(e) => update("language", e.target.value)}
          >
            <option value="zh">中文</option>
            <option value="en">English</option>
          </select>
        </Row>
        <Row label="粘贴后删除" desc="粘贴后从历史中移除该条">
          <button
            className={`switch ${settings.delete_after_paste ? "on" : ""}`}
            onClick={() => update("delete_after_paste", !settings.delete_after_paste)}
          />
        </Row>
        <Row label="粘贴后移到顶部" desc="使用过的条目排序置顶">
          <button
            className={`switch ${settings.move_to_top_after_paste ? "on" : ""}`}
            onClick={() =>
              update("move_to_top_after_paste", !settings.move_to_top_after_paste)
            }
          />
        </Row>
        <Row label="方向键选择" desc="允许 ↑↓ 方向键在列表中移动选择">
          <button
            className={`switch ${settings.arrow_key_selection ? "on" : ""}`}
            onClick={() =>
              update("arrow_key_selection", !settings.arrow_key_selection)
            }
          />
        </Row>
      </Group>

      <Group title="系统行为">
        <Row label="开机自启" desc="登录系统后后台启动本程序">
          <button
            className={`switch ${settings.autostart ? "on" : ""}`}
            onClick={() => update("autostart", !settings.autostart)}
          />
        </Row>
        <Row label="隐藏托盘图标" desc="隐藏右下角托盘图标，仍可用全局热键唤起">
          <button
            className={`switch ${settings.hide_tray_icon ? "on" : ""}`}
            onClick={() => update("hide_tray_icon", !settings.hide_tray_icon)}
          />
        </Row>
        <Row label="边缘停靠" desc="主窗口贴边收缩为窄条，鼠标靠近呼出">
          <button
            className={`switch ${settings.edge_docking ? "on" : ""}`}
            onClick={() => update("edge_docking", !settings.edge_docking)}
          />
        </Row>
        <Row label="跟随鼠标呼出" desc="主窗口在光标下方定位，关闭则居中显示">
          <button
            className={`switch ${settings.follow_mouse ? "on" : ""}`}
            onClick={() => update("follow_mouse", !settings.follow_mouse)}
          />
        </Row>
        <Row label="系统通知" desc="队列就绪等事件推送系统通知">
          <button
            className={`switch ${settings.notify_enabled ? "on" : ""}`}
            onClick={() => update("notify_enabled", !settings.notify_enabled)}
          />
        </Row>
        <Row label="复制提示音" desc="复制成功时播放短提示音">
          <button
            className={`switch ${settings.sound_feedback ? "on" : ""}`}
            onClick={() => update("sound_feedback", !settings.sound_feedback)}
          />
        </Row>
        <Row label="粘贴提示音" desc="粘贴成功时也播放提示音">
          <button
            className={`switch ${settings.sound_paste ? "on" : ""}`}
            onClick={() => update("sound_paste", !settings.sound_paste)}
          />
        </Row>
        <Row label="音量" desc={`${Math.round((settings.sound_volume || 0.12) * 100)}%`}>
          <input
            type="range"
            min={0}
            max={1}
            step={0.05}
            value={settings.sound_volume || 0.12}
            onChange={(e) => update("sound_volume", Number(e.target.value))}
          />
        </Row>
      </Group>

      <Group title="剪贴板设置">
        <Row label="自动去重" desc="跳过与最近重复的内容">
          <button
            className={`switch ${settings.deduplicate ? "on" : ""}`}
            onClick={() => update("deduplicate", !settings.deduplicate)}
          />
        </Row>
        <Row label="采集文件" desc="记录复制的文件路径">
          <button
            className={`switch ${settings.capture_files ? "on" : ""}`}
            onClick={() => update("capture_files", !settings.capture_files)}
          />
        </Row>
        <Row label="采集富文本" desc="保留复制内容的格式信息">
          <button
            className={`switch ${settings.capture_rich_text ? "on" : ""}`}
            onClick={() => update("capture_rich_text", !settings.capture_rich_text)}
          />
        </Row>
        <Row label="历史保留天数" desc="非置顶条目超过天数自动清理，0 表示永不过期">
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
        <Row label="顺序模式" desc="新采集条目自动加入粘贴队列，便于逐条顺序粘贴">
          <button
            className={`switch ${settings.sequential_mode ? "on" : ""}`}
            onClick={() => update("sequential_mode", !settings.sequential_mode)}
          />
        </Row>
      </Group>

      <Group title="采集规则">
        <Row label="忽略的应用" desc="这些程序里复制的内容不会被记录">
          <div className="ignore-list">
            <div className="ignore-list__row">
              <input
                className="ignore-list__input"
                value={appInput}
                placeholder="程序名，如 微信 / chrome"
                onChange={(e) => setAppInput(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") addIgnored();
                }}
              />
              <button className="btn" onClick={addIgnored}>
                添加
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
              支持可执行名或程序名，自动忽略 .exe 后缀与大小写
            </div>
          </div>
        </Row>
        <Row
          label="按应用采集策略"
          desc="为指定程序配置不记录或记录后脱敏，优先级高于上方忽略名单"
        >
          <div className="policy-list">
            {settings.appCleanupPolicies.map((p) => (
              <PolicyCard
                key={p.id}
                policy={p}
                onChange={(patch) => updatePolicy(p.id, patch)}
                onDelete={() => removePolicy(p.id)}
              />
            ))}
            <button className="btn" onClick={addPolicy}>
              <Plus size={13} /> 新增策略
            </button>
          </div>
        </Row>
      </Group>

      <Group title="隐私">
        <Row label="敏感信息脱敏" desc="开启后在预览中隐藏下列敏感内容">
          <button
            className={`switch ${settings.privacy_protection ? "on" : ""}`}
            onClick={() => update("privacy_protection", !settings.privacy_protection)}
          />
        </Row>
        <Row label="手机号">
          <button
            className={`switch ${settings.mask_phone ? "on" : ""}`}
            onClick={() => update("mask_phone", !settings.mask_phone)}
          />
        </Row>
        <Row label="邮箱">
          <button
            className={`switch ${settings.mask_email ? "on" : ""}`}
            onClick={() => update("mask_email", !settings.mask_email)}
          />
        </Row>
        <Row label="身份证号">
          <button
            className={`switch ${settings.mask_id_card ? "on" : ""}`}
            onClick={() => update("mask_id_card", !settings.mask_id_card)}
          />
        </Row>
        <Row label="自定义脱敏规则" desc="正则表达式，命中的片段整体掩码">
          <div className="ignore-list">
            <div className="ignore-list__row">
              <input
                className="ignore-list__input"
                value={customInput}
                placeholder="正则，如 工号\d+"
                onChange={(e) => setCustomInput(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") addCustomPattern();
                }}
              />
              <button className="btn" onClick={addCustomPattern}>
                添加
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

      <Group title="外观">
        <Row label="皮肤">
          <select
            value={SKINS.some((x) => x.value === settings.theme) ? settings.theme : "glass"}
            onChange={(e) => update("theme", e.target.value)}
          >
            {SKINS.map((s) => (
              <option key={s.value} value={s.value}>
                {s.label}
              </option>
            ))}
          </select>
        </Row>
        <Row label="颜色模式">
          <select
            value={settings.color_mode}
            onChange={(e) => update("color_mode", e.target.value)}
          >
            <option value="auto">跟随系统</option>
            <option value="light">浅色</option>
            <option value="dark">深色</option>
          </select>
        </Row>
        <Row label="背景透明度" desc={`${Math.round((settings.background_opacity || 0.72) * 100)}%`}>
          <input
            type="range"
            min={0.3}
            max={1}
            step={0.01}
            value={settings.background_opacity || 0.72}
            onChange={(e) => update("background_opacity", Number(e.target.value))}
          />
        </Row>
        <Row label="自定义背景图" desc="选择本地图片作为毛玻璃底衬">
          <div className="bg-picker">
            <button className="btn" onClick={pickBackground}>
              <ImagePlus size={14} /> 选择图片
            </button>
            {settings.custom_background && (
              <button className="btn btn--danger" onClick={clearBackground} title="清除背景图">
                <Trash2 size={14} /> 清除
              </button>
            )}
          </div>
        </Row>
        <Row label="紧凑模式" desc="压缩卡片间距与行距">
          <button
            className={`switch ${settings.compact_mode ? "on" : ""}`}
            onClick={() => update("compact_mode", !settings.compact_mode)}
          />
        </Row>
        <Row label="列表字号">
          <select
            value={settings.font_size}
            onChange={(e) => update("font_size", Number(e.target.value))}
          >
            <option value={0}>小</option>
            <option value={1}>中</option>
            <option value={2}>大</option>
          </select>
        </Row>
        <Row label="双栏详情" desc="关闭后点击条目不再侧栏展开详情">
          <button
            className={`switch ${settings.split_view ? "on" : ""}`}
            onClick={() => update("split_view", !settings.split_view)}
          />
        </Row>
        <Row label="点击仅复制" desc="点击卡片直接复制，不进入详情选中">
          <button
            className={`switch ${settings.click_copy_only ? "on" : ""}`}
            onClick={() => update("click_copy_only", !settings.click_copy_only)}
          />
        </Row>
      </Group>

      <Group title="快捷键">
        {HOTKEY_FIELDS.map((f) => (
          <Row key={f.key} label={f.label}>
            <HotkeyRecorder
              value={settings[f.key]}
              recording={recording === f.key}
              onStart={() => startRecord(f.key)}
              onCapture={capture(f.key)}
            />
          </Row>
        ))}
        {hotkeyError && <div className="hotkey-error">{hotkeyError}</div>}
      </Group>

      <Group title="默认打开程序">
        {APP_TARGETS.map((t) => {
          const prog = settings.app_overrides[t.type]?.trim() ?? "";
          return (
            <Row
              key={t.type}
              label={t.label}
              desc={prog ? appNameOf(prog) : "跟随系统默认应用"}
            >
              <div className="override-actions">
                <button className="btn" onClick={() => pickApp(t.type)}>
                  选择程序
                </button>
                {prog && (
                  <button className="btn ghost" onClick={() => clearApp(t.type)}>
                    清除
                  </button>
                )}
              </div>
            </Row>
          );
        })}
      </Group>

      <Group title="关于与更新">
        <Row label="当前版本" desc={updateStatus?.note || undefined}>
          <span className="settings-value">
            {updateStatus?.currentVersion ?? "—"}
          </span>
        </Row>
        <Row label="更新渠道">
          <select
            value={settings.update_channel}
            onChange={(e) => update("update_channel", e.target.value)}
          >
            <option value="stable">稳定版</option>
            <option value="beta">测试版</option>
          </select>
        </Row>
        <Row label="启动时自动检查更新" desc="配置更新渠道后生效">
          <button
            className={`switch ${settings.auto_update_check ? "on" : ""}`}
            onClick={() => update("auto_update_check", !settings.auto_update_check)}
          />
        </Row>
        <Row label="检查更新">
          <button className="btn" onClick={refreshUpdate}>
            检查更新
          </button>
        </Row>
      </Group>
    </div>
  );
}
