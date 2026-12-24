// 从 CHANGELOG.md 生成前端可用的版本分版清单（文字归档，不含构建产物）
// 用法：node scripts/gen_version_history.cjs（CI 会重跑并与仓库里的生成结果比对，防止漏更）
const fs = require("fs");
const path = require("path");

const root = path.resolve(__dirname, "..");
const md = fs.readFileSync(path.join(root, "CHANGELOG.md"), "utf8").replace(/\r\n/g, "\n");
const lines = md.split("\n");

const clean = (s) =>
  s
    .replace(/`/g, "")
    .replace(/\*\*/g, "")
    .replace(/\[([^\]]+)\]\([^)]+\)/g, "$1")
    .trim();

// 按版本标题切块，块内优先取第一个 ### 小标题；没有再退回首段
const blocks = [];
let cur = null;
for (const line of lines) {
  const h = line.match(/^## \[([\d.]+)\]\s*-\s*(\d{4}-\d{2}-\d{2})\s*$/);
  if (h) {
    cur = { v: h[1], date: h[2], body: [] };
    blocks.push(cur);
    continue;
  }
  if (/^##\s/.test(line)) {
    cur = null;
    continue;
  }
  if (cur) cur.body.push(line);
}

const cap = (s, n) => (s.length > n ? s.slice(0, n).replace(/[，、：,:\s]+$/, "") + "…" : s);

// bullet 里通常以 **加粗短语** 开头，优先取它；否则取第一个标点前的短句
const phraseOf = (bullet) => {
  const raw = clean(bullet);
  const bold = raw.match(/^\*\*([^*]{2,30})\*\*/);
  if (bold) return clean(bold[1]).replace(/[：:]\s*$/, "");
  const head = raw.split(/[：:，。（(；;]/)[0];
  return cap(head, 22);
};

const firstBullet = (body, from) => {
  for (let i = from + 1; i < body.length; i++) {
    const l = body[i];
    if (/^###\s+/.test(l)) break;
    const b = l.match(/^\s*[-*]\s+(.+)$/);
    if (b) {
      const p = phraseOf(b[1]);
      if (p) return p;
    }
  }
  return "";
};

const KINDS = ["新增", "优化", "修复"];
const kindOf = (s) => KINDS.find((k) => s.startsWith(k)) || "调整";

const out = blocks.map((b) => {
  const idx = b.body.findIndex((l) => /^###\s+/.test(l));
  if (idx >= 0) {
    const title = clean(b.body[idx].replace(/^###\s+/, ""));
    if (title.length > 4) {
      const k = kindOf(title);
      const detail = title.replace(/^新增\s*[·・]\s*|^优化\s*[·・]\s*|^修复\s*[·・]\s*/, "");
      return { v: b.v, date: b.date, kind: k, note: cap(detail, 26) };
    }
    const detail = firstBullet(b.body, idx);
    return { v: b.v, date: b.date, kind: kindOf(title), note: cap(detail, 26) };
  }
  const para = b.body.find((l) => {
    const p = l.trim();
    return p && !p.startsWith("#") && !p.startsWith("|") && !p.startsWith("-") && !p.startsWith(">");
  });
  return { v: b.v, date: b.date, kind: "调整", note: cap(clean(para || ""), 26) };
});

const ts = `// 由 scripts/gen_version_history.cjs 从 CHANGELOG.md 生成，请勿手改。
// 版本分版清单：只记版号、日期、分类与一句话摘要，完整变更见仓库 CHANGELOG.md。

export type VersionKind = "新增" | "优化" | "修复" | "调整";

export interface VersionEntry {
  v: string;
  date: string;
  kind: VersionKind;
  note: string;
}

export const VERSION_HISTORY: VersionEntry[] = ${JSON.stringify(out, null, 2)};
`;
fs.writeFileSync(path.join(root, "src", "shared", "versionHistory.ts"), ts, "utf8");
console.log(`versions = ${out.length}, bytes = ${Buffer.byteLength(ts)}`);
console.log(out.slice(0, 8).map((e) => `${e.v} ${e.date} [${e.kind}] ${e.note}`).join("\n"));
console.log("...");
console.log(out.slice(-6).map((e) => `${e.v} ${e.date} [${e.kind}] ${e.note}`).join("\n"));
