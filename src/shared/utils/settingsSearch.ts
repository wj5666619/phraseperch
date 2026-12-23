/// 设置项搜索的纯函数：规范化查询、逐词匹配、命中切片。
/// 设置页有 90+ 开关与 300+ 条文案，靠滚动找开关成本很高，这里提供可单测的检索内核。

export interface HighlightPart {
  text: string;
  hit: boolean;
}

/// 规范化：去首尾空白、合并连续空白、小写。
export function normalizeQuery(raw: string): string {
  return raw.trim().toLowerCase().replace(/[\s\u3000]+/g, " ");
}

/// 逐词与运算：查询里每个词都要在 label + desc 里出现，顺序不限。
export function matchesQuery(label: string, desc: string | undefined, query: string): boolean {
  const q = normalizeQuery(query);
  if (!q) return true;
  const hay = `${label} ${desc ?? ""}`.toLowerCase();
  return q.split(" ").every((word) => word.length > 0 && hay.includes(word));
}

/// 把文本按命中词切成片段，供 <mark> 渲染；重叠区间会合并。
export function highlightParts(text: string, query: string): HighlightPart[] {
  if (!text) return [{ text: "", hit: false }];
  const q = normalizeQuery(query);
  if (!q) return [{ text, hit: false }];
  const lower = text.toLowerCase();
  const ranges: [number, number][] = [];
  for (const word of q.split(" ")) {
    if (!word) continue;
    let i = lower.indexOf(word);
    while (i >= 0) {
      ranges.push([i, i + word.length]);
      i = lower.indexOf(word, i + word.length);
    }
  }
  if (!ranges.length) return [{ text, hit: false }];
  ranges.sort((a, b) => a[0] - b[0]);
  const merged: [number, number][] = [];
  for (const range of ranges) {
    const last = merged[merged.length - 1];
    if (last && range[0] <= last[1]) {
      last[1] = Math.max(last[1], range[1]);
    } else {
      merged.push([range[0], range[1]]);
    }
  }
  const parts: HighlightPart[] = [];
  let cursor = 0;
  for (const [start, end] of merged) {
    if (start > cursor) parts.push({ text: text.slice(cursor, start), hit: false });
    parts.push({ text: text.slice(start, end), hit: true });
    cursor = end;
  }
  if (cursor < text.length) parts.push({ text: text.slice(cursor), hit: false });
  return parts;
}
