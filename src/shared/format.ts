/// 相对时间格式化
export function formatRelative(ts: number): string {
  if (!ts) return "";
  const diff = Date.now() - ts;
  const min = Math.floor(diff / 60000);
  if (min < 1) return "刚刚";
  if (min < 60) return `${min} 分钟前`;
  const hour = Math.floor(min / 60);
  if (hour < 24) return `${hour} 小时前`;
  const day = Math.floor(hour / 24);
  if (day < 30) return `${day} 天前`;
  const d = new Date(ts);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(
    d.getDate()
  ).padStart(2, "0")}`;
}

/// 判断时间戳是否落在所选日期段内。
export function inDateRange(ts: number, range: string): boolean {
  if (!range || !ts) return true;
  const now = new Date();
  const startOfToday = new Date(
    now.getFullYear(),
    now.getMonth(),
    now.getDate()
  ).getTime();
  const day = new Date(
    new Date(ts).getFullYear(),
    new Date(ts).getMonth(),
    new Date(ts).getDate()
  ).getTime();
  switch (range) {
    case "today":
      return day === startOfToday;
    case "yesterday":
      return day === startOfToday - 86400000;
    case "7d":
      return ts >= startOfToday - 6 * 86400000;
    case "30d":
      return ts >= startOfToday - 29 * 86400000;
    default:
      return true;
  }
}

export const TYPE_META: Record<
  string,
  { label: string; color: string }
> = {
  text: { label: "文字", color: "#5b8cff" },
  link: { label: "URL", color: "#22c55e" },
  image: { label: "图片", color: "#a855f7" },
  file: { label: "文件", color: "#f59e0b" },
  code: { label: "代码", color: "#f97316" },
  video: { label: "视频", color: "#ef4444" },
  rich_text: { label: "带格式", color: "#14b8a6" },
};
