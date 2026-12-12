import { useMemo } from "react";
import { sanitizeHtml } from "../lib/sanitizeHtml";

interface HtmlPreviewProps {
  html?: string | null;
  text?: string;
  className?: string;
}

/// 富文本片段预览：有 HTML 快照则消毒后渲染，否则回退纯文本。
export default function HtmlPreview({ html, text, className }: HtmlPreviewProps) {
  const safe = useMemo(
    () => (html && html.trim() ? sanitizeHtml(html) : ""),
    [html]
  );

  const cls = `html-preview ${className ?? ""}`;
  if (safe) {
    return (
      <div className={cls} dangerouslySetInnerHTML={{ __html: safe }} />
    );
  }
  return <div className={cls}>{text}</div>;
}
