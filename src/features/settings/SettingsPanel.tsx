import { useEffect, useState } from "react";
import { X, ImagePlus, Trash2 } from "lucide-react";
import { open } from "@tauri-apps/plugin-dialog";
import { convertFileSrc } from "@tauri-apps/api/core";
import type { Settings } from "../../shared/types";
import { api } from "../../shared/ipc";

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

export default function SettingsPanel() {
  const [settings, setSettings] = useState<Settings | null>(null);
  const [recording, setRecording] = useState<HotkeyField | null>(null);
  const [hotkeyError, setHotkeyError] = useState("");
  const [appInput, setAppInput] = useState("");

  useEffect(() => {
    api.getSettings().then(setSettings);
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

  return (
    <div className="settings-panel">
      <Group title="常规设置">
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
        <Row label="提示音" desc="复制、粘贴成功时播放短提示音">
          <button
            className={`switch ${settings.sound_feedback ? "on" : ""}`}
            onClick={() => update("sound_feedback", !settings.sound_feedback)}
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
      </Group>

      <Group title="隐私">
        <Row label="敏感信息脱敏" desc="预览中隐藏手机号、邮箱、身份证">
          <button
            className={`switch ${settings.privacy_protection ? "on" : ""}`}
            onClick={() => update("privacy_protection", !settings.privacy_protection)}
          />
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
    </div>
  );
}
