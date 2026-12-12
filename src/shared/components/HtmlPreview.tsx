import { useMemo } from "react";
import { sanitizeHtml } from "../lib/sanitizeHtml";

interface HtmlPreviewProps {
  html?: string | null;
  text?: string;
  className?: string;
  /** 是否渲染 HTML 快照；false 时仅展示纯文本 */
  rich?: boolean;
}

/// 富文本片段预览：有 HTML 快照则消毒后渲染，否则回退纯文本。
export default function HtmlPreview({ html, text, className, rich = true }: HtmlPreviewProps) {
  const safe = useMemo(
    () => (rich && html && html.trim() ? sanitizeHtml(html) : ""),
    [html, rich]
  );

  const cls = `html-preview ${className ?? ""}`;
  if (safe) {
    return (
      <div className={cls} dangerouslySetInnerHTML={{ __html: safe }} />
    );
  }
  return <div className={cls}>{text}</div>;
}
