// 原生配色盘：内置强调色板 + 自定义主色，覆写 --accent 系列 CSS 变量。
// 背景深浅仍由皮肤决定，这里只调整强调色。

export interface PaletteEntry {
  id: string;
  labelKey: string;
  color: string;
}

export const PALETTES: PaletteEntry[] = [
  { id: "default", labelKey: "settings.palette.default", color: "#5b8cff" },
  { id: "sakura", labelKey: "settings.palette.sakura", color: "#ec4899" },
  { id: "mint", labelKey: "settings.palette.mint", color: "#238368" },
  { id: "lavender", labelKey: "settings.palette.lavender", color: "#8655bb" },
  { id: "amber", labelKey: "settings.palette.amber", color: "#d98a3d" },
];

const HEX_RE = /^#[\da-f]{6}$/i;

/** 校验并规范化自定义色，非法返回 undefined。 */
export function normalizeCustomColor(color?: string): string | undefined {
  return HEX_RE.test(color || "") ? color!.toLowerCase() : undefined;
}

/** 解析配色盘标识为 hex 主色；空/default 或自定义非法时返回 undefined（沿用皮肤默认）。 */
export function resolvePaletteColor(palette?: string): string | undefined {
  if (!palette || palette === "default") return undefined;
  if (palette.startsWith("custom:")) {
    return normalizeCustomColor(palette.slice(7));
  }
  return PALETTES.find((p) => p.id === palette)?.color;
}

type RGB = [number, number, number];

function hexToRgb(hex: string): RGB {
  return [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16)) as RGB;
}

function luminance(rgb: RGB): number {
  return rgb
    .map((v) => {
      const n = v / 255;
      return n <= 0.04045 ? n / 12.92 : ((n + 0.055) / 1.055) ** 2.4;
    })
    .reduce((sum, v, i) => sum + v * [0.2126, 0.7152, 0.0722][i], 0);
}

export function colorContrast(a: string, b: string): number {
  const l = [luminance(hexToRgb(a)), luminance(hexToRgb(b))].sort((x, y) => x - y);
  return (l[1] + 0.05) / (l[0] + 0.05);
}

/** 主色上的可读前景色：白或黑。 */
export function foregroundOn(color: string): string {
  return colorContrast(color, "#ffffff") >= colorContrast(color, "#000000")
    ? "#ffffff"
    : "#000000";
}

/** 计算配色盘需要覆写的 CSS 变量；default 返回空对象。 */
export function accentVars(palette: string): Record<string, string> {
  const color = resolvePaletteColor(palette);
  if (!color) return {};
  const [r, g, b] = hexToRgb(color);
  return {
    "--accent": color,
    "--accent-rgb": `${r}, ${g}, ${b}`,
    "--accent-2": color,
  };
}
