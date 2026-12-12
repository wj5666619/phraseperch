/// 轻量 HTML 片段消毒：剥离危险节点与事件属性，保留常见富文本格式。
/// 仅用于本地剪贴板内容预览，不面向不可信远程页面。

const DANGER_TAGS = new Set([
  "script",
  "iframe",
  "object",
  "embed",
  "link",
  "meta",
  "form",
  "input",
  "button",
  "textarea",
  "select",
  "option",
  "noscript",
  "svg",
  "math",
  "audio",
  "video",
  "canvas",
]);

const DANGER_ATTR_PREFIX = ["on"];

function isDangerUrl(value: string): boolean {
  return /^\s*javascript:/i.test(value);
}

export function sanitizeHtml(dirty: string): string {
  if (!dirty) return "";
  const doc = new DOMParser().parseFromString(dirty, "text/html");
  doc.body.querySelectorAll("*").forEach((el) => {
    const tag = el.tagName.toLowerCase();
    if (DANGER_TAGS.has(tag)) {
      el.remove();
      return;
    }
    Array.from(el.attributes).forEach((attr) => {
      const name = attr.name.toLowerCase();
      if (
        DANGER_ATTR_PREFIX.some((p) => name.startsWith(p)) ||
        ((name === "href" || name === "src") && isDangerUrl(attr.value))
      ) {
        el.removeAttribute(attr.name);
      }
    });
  });
  doc.body.querySelectorAll("a").forEach((a) => {
    a.setAttribute("target", "_blank");
    a.setAttribute("rel", "noopener noreferrer");
  });
  return doc.body.innerHTML;
}
