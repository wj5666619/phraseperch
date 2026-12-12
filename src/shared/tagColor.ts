import type { CSSProperties } from "react";

/// 标签配色板：色相拉开，与琉璃/毛玻璃基调协调。
export const TAG_PALETTE = [
  "#5b8cff",
  "#22c55e",
  "#a855f7",
  "#f59e0b",
  "#f97316",
  "#14b8a6",
  "#ef4444",
  "#ec4899",
  "#0ea5e9",
  "#84cc16",
];

/// 手工覆盖的标签配色（标签名小写 → hex），由设置同步进来。
let overrides: Record<string, string> = {};

export function setTagOverrides(map: Record<string, string> | undefined) {
  overrides = map ?? {};
}

/// 稳定字符串哈希，保证同一标签每次配色一致。
function hashString(input: string): number {
  let h = 0;
  for (let i = 0; i < input.length; i += 1) {
    h = (h * 31 + input.charCodeAt(i)) >>> 0;
  }
  return h;
}

/// 取标签主色 hex：优先手工覆盖，否则哈希自动配色。
export function tagColor(tag: string): string {
  const key = tag.trim().toLowerCase();
  if (overrides[key]) return overrides[key];
  return TAG_PALETTE[hashString(key) % TAG_PALETTE.length];
}

/// 生成标签 chip 的内联样式：主色文字 + 半透明底色 + 同色描边。
export function tagStyle(tag: string): CSSProperties {
  const color = tagColor(tag);
  return {
    color,
    backgroundColor: `${color}1f`,
    borderColor: `${color}38`,
  };
}
