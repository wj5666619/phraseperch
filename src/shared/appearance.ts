import { convertFileSrc } from "@tauri-apps/api/core";
import { accentVars } from "./utils/palette";
import type { Settings } from "./types";

/**
 * 把设置里的皮肤、配色模式、字号、紧凑度、强调色与自定义背景写到 body，
 * 主窗与各独立面板窗共用同一套底板 / 主题变量，避免独立窗黑屏或配色丢失。
 */
export function applyAppearance(s: Settings) {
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
  } else {
    document.body.style.removeProperty("--bg-image");
  }
}
