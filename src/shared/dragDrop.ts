import type { ClipboardEntry } from "./types";

/** 本地路径转 file:// URI，单独编码 # 与 ?，避免把路径截断。 */
const normalizeFileUri = (rawPath: string): string => {
  const p = rawPath.trim();
  if (p.startsWith("file://")) return p;
  const normalized = p.replace(/\\/g, "/");
  const encoded = encodeURI(normalized).replace(/#/g, "%23").replace(/\?/g, "%3F");
  return `file://${normalized.startsWith("/") ? "" : "/"}${encoded}`;
};

const escapeHtml = (text: string): string =>
  text
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");

/** 取出条目可落地的文件路径（file/video 来自多行 content，image 为落盘原图）。 */
export const entryFilePaths = (item: ClipboardEntry): string[] => {
  if (item.content_type === "file" || item.content_type === "video") {
    return item.content.split("\n").map((p) => p.trim()).filter(Boolean);
  }
  if (item.content_type === "image" && !item.content.startsWith("data:")) {
    return [item.content.trim()].filter(Boolean);
  }
  return [];
};

/**
 * 回填 HTML5 dataTransfer 各落点格式（后端原生拖拽不可用时的回退）。
 * 对齐 TieZ setupDragDataTransfer：文件给 uri-list，链接给 HTML 锚点，富文本/代码给 HTML 片段。
 */
export const setupDragDataTransfer = (
  dt: DataTransfer,
  item: ClipboardEntry,
  filePaths: string[]
): void => {
  dt.effectAllowed = "copyMove";
  const type = item.content_type;

  if (type === "file" || type === "video") {
    const paths = (filePaths.length > 0 ? filePaths : item.content.split("\n"))
      .map((p) => p.trim())
      .filter(Boolean);
    const uris = paths.map(normalizeFileUri).join("\r\n");
    dt.setData("text/uri-list", uris);
    dt.setData("text/plain", paths.join("\n"));
    const first = paths[0];
    if (first) {
      const fileName = first.split(/[\\/]/).pop() || "file";
      const uri = normalizeFileUri(first);
      try {
        dt.setData("DownloadURL", `application/octet-stream:${fileName}:${uri}`);
      } catch {}
    }
    return;
  }

  if (type === "link") {
    const url = item.content.trim();
    dt.setData("text/uri-list", url);
    dt.setData("text/plain", url);
    dt.setData("text/html", `<a href="${escapeHtml(url)}">${escapeHtml(url)}</a>`);
    return;
  }

  if (type === "image") {
    if (item.content.startsWith("data:")) {
      dt.setData("text/html", `<img src="${item.content}" />`);
      dt.setData("text/plain", "[Image]");
      return;
    }
    const trimmed = item.content.trim();
    const uri = normalizeFileUri(trimmed);
    dt.setData("text/uri-list", uri);
    dt.setData("text/plain", trimmed);
    dt.setData("text/html", `<img src="${uri}" />`);
    const fileName = trimmed.split(/[\\/]/).pop() || "image.png";
    try {
      dt.setData("DownloadURL", `application/octet-stream:${fileName}:${uri}`);
    } catch {}
    return;
  }

  if (type === "rich_text") {
    if (item.html_content) dt.setData("text/html", item.html_content);
    dt.setData("text/plain", item.content);
    return;
  }

  if (type === "code") {
    dt.setData("text/plain", item.content);
    dt.setData("text/html", `<pre><code>${escapeHtml(item.content)}</code></pre>`);
    return;
  }

  dt.setData("text/plain", item.content);
};

/** 原生拖拽要带出的载荷；无文件也无文本时返回 null。 */
export type NativeDragPayload = {
  files: string[];
  text: string | null;
  html: string | null;
  url: string | null;
};

export const nativeDragPayload = (
  item: ClipboardEntry,
  filePaths: string[]
): NativeDragPayload | null => {
  const none: NativeDragPayload = { files: [], text: null, html: null, url: null };
  const type = item.content_type;

  if (type === "file" || type === "video" || type === "image") {
    if (item.content.startsWith("data:")) return null;
    const paths = (type === "file" && filePaths.length > 0 ? filePaths : item.content.split("\n"))
      .map((p) => p.trim())
      .filter(Boolean);
    return paths.length > 0 ? { ...none, files: paths } : null;
  }

  if (type === "link") {
    const url = item.content.trim();
    return { ...none, text: url, url };
  }

  if (type === "rich_text") {
    return { ...none, text: item.content, html: item.html_content ?? null };
  }

  if (type === "code") {
    const escaped = escapeHtml(item.content);
    return { ...none, text: item.content, html: `<pre><code>${escaped}</code></pre>` };
  }

  return item.content ? { ...none, text: item.content } : null;
};

const badgeLabel = (item: ClipboardEntry, filePaths: string[]): string => {
  const type = item.content_type;
  if (type === "file" || type === "video") {
    const paths = (filePaths.length > 0 ? filePaths : item.content.split("\n"))
      .map((p) => p.trim())
      .filter(Boolean);
    if (paths.length > 1) return `${paths.length} items`;
    return paths[0]?.split(/[\\/]/).pop() || item.content.split(/[\\/]/).pop() || "File";
  }
  if (type === "image") return "Image";
  if (type === "link") return item.content.replace(/^https?:\/\//, "");
  return item.content.trim().replace(/\s+/g, " ");
};

/**
 * 生成透明底的拖拽预览徽章（canvas）。后端取其 PNG 作为系统拖拽图，
 * 前端 HTML5 回退也可把它作为 setDragImage 源。
 */
export const createDragGhostBadge = (
  item: ClipboardEntry,
  filePaths: string[],
  theme: string,
  scale = 1
): HTMLCanvasElement => {
  let labelText = badgeLabel(item, filePaths)
    .replace(/[‎‏‪-‮⁦-⁩]/g, "")
    .replace(/\s+/g, " ");
  const characters = Array.from(labelText);
  if (characters.length > 24) labelText = characters.slice(0, 22).join("") + "…";

  const badge = document.createElement("canvas");
  const ctx = badge.getContext("2d");
  if (!ctx) throw new Error("Unable to create drag preview");

  const font = '500 12px -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif';
  ctx.font = font;
  ctx.direction = "ltr";
  ctx.textAlign = "left";
  ctx.textBaseline = "alphabetic";

  const measure = (text: string) => {
    const m = ctx.measureText(text);
    return Math.max(m.width, m.actualBoundingBoxRight) + Math.max(0, m.actualBoundingBoxLeft);
  };
  while (measure(labelText) > 170) {
    labelText = Array.from(labelText.replace(/…$/, "")).slice(0, -1).join("") + "…";
  }

  const metrics = ctx.measureText(labelText);
  const labelLeft = 38;
  const labelWidth = Math.ceil(measure(labelText));
  const ascent = Math.max(0, metrics.actualBoundingBoxAscent);
  const descent = Math.max(0, metrics.actualBoundingBoxDescent);
  const width = labelLeft + labelWidth + 18;
  const height = 34;

  badge.width = Math.round(width * scale);
  badge.height = Math.round(height * scale);
  badge.className = "drag-ghost-badge";
  Object.assign(badge.style, {
    position: "fixed",
    top: "0",
    left: "0",
    zIndex: "999999",
    pointerEvents: "none",
    width: `${width}px`,
    height: `${height}px`,
    borderRadius: "17px",
    background: "transparent",
  });
  ctx.setTransform(scale, 0, 0, scale, 0, 0);

  const isDark = theme === "dark" || document.body.dataset.theme === "dark";
  const centerY = height / 2;

  const roundRect = (x: number, y: number, w: number, h: number, r: number) => {
    ctx.beginPath();
    ctx.moveTo(x + r, y);
    ctx.arcTo(x + w, y, x + w, y + h, r);
    ctx.arcTo(x + w, y + h, x, y + h, r);
    ctx.arcTo(x, y + h, x, y, r);
    ctx.arcTo(x, y, x + w, y, r);
    ctx.closePath();
  };

  roundRect(0.5, 0.5, width - 1, height - 1, centerY - 0.5);
  ctx.fillStyle = isDark ? "#18181c" : "#ffffff";
  ctx.fill();
  ctx.strokeStyle = isDark ? "rgba(255,255,255,0.16)" : "rgba(0,0,0,0.12)";
  ctx.lineWidth = 1;
  ctx.stroke();

  ctx.beginPath();
  ctx.arc(19, centerY, 11, 0, Math.PI * 2);
  ctx.fillStyle =
    getComputedStyle(document.documentElement).getPropertyValue("--accent-color").trim() || "#3b82f6";
  ctx.fill();

  ctx.save();
  roundRect(1, 1, width - 2, height - 2, centerY - 1);
  ctx.clip();
  ctx.font = font;
  ctx.fillStyle = isDark ? "#f4f4f5" : "#18181b";
  ctx.fillText(labelText, labelLeft + Math.max(0, metrics.actualBoundingBoxLeft), centerY + (ascent - descent) / 2);
  ctx.restore();

  return badge;
};
