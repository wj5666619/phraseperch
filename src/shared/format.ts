/// 相对时间格式化；lang 为当前界面语言，缺省中文。
export function formatRelative(ts: number, lang: "zh" | "en" = "zh"): string {
  if (!ts) return "";
  const diff = Date.now() - ts;
  const min = Math.floor(diff / 60000);
  const en = lang === "en";
  if (min < 1) return en ? "just now" : "刚刚";
  if (min < 60) return en ? `${min} min ago` : `${min} 分钟前`;
  const hour = Math.floor(min / 60);
  if (hour < 24) return en ? `${hour} h ago` : `${hour} 小时前`;
  const day = Math.floor(hour / 24);
  if (day < 30) return en ? `${day} d ago` : `${day} 天前`;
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

/// 计算日期段对应的起止时间戳（半开区间），供服务端检索使用。
export function dateRangeBounds(
  range: string
): { start: number | null; end: number | null } {
  if (!range) return { start: null, end: null };
  const now = new Date();
  const startOfToday = new Date(
    now.getFullYear(),
    now.getMonth(),
    now.getDate()
  ).getTime();
  const DAY = 86400000;
  switch (range) {
    case "today":
      return { start: startOfToday, end: startOfToday + DAY };
    case "yesterday":
      return { start: startOfToday - DAY, end: startOfToday };
    case "7d":
      return { start: startOfToday - 6 * DAY, end: null };
    case "30d":
      return { start: startOfToday - 29 * DAY, end: null };
    default:
      return { start: null, end: null };
  }
}

export const TYPE_META: Record<string, { label: string; color: string }> = {
  text: { label: "文字", color: "#5b8cff" },
  link: { label: "URL", color: "#22c55e" },
  image: { label: "图片", color: "#a855f7" },
  file: { label: "文件", color: "#f59e0b" },
  code: { label: "代码", color: "#f97316" },
  otp: { label: "验证码", color: "#8b5cf6" },
  video: { label: "视频", color: "#ef4444" },
  rich_text: { label: "带格式", color: "#14b8a6" },
};
