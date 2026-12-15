import { describe, it, expect } from "vitest";
import {
  formatRelative,
  inDateRange,
  dateRangeBounds,
} from "../format";

const MIN = 60_000;
const HOUR = 60 * MIN;
const DAY = 24 * HOUR;

describe("formatRelative", () => {
  it("空时间戳返回空串", () => {
    expect(formatRelative(0)).toBe("");
  });

  it("一分钟内显示刚刚 / just now", () => {
    const now = Date.now();
    expect(formatRelative(now - 30 * 1000, "zh")).toBe("刚刚");
    expect(formatRelative(now - 30 * 1000, "en")).toBe("just now");
  });

  it("分钟 / 小时 / 天分支", () => {
    const now = Date.now();
    expect(formatRelative(now - 10 * MIN, "zh")).toBe("10 分钟前");
    expect(formatRelative(now - 3 * HOUR, "zh")).toBe("3 小时前");
    expect(formatRelative(now - 2 * DAY, "en")).toBe("2 d ago");
  });

  it("超过 30 天返回日期串", () => {
    const ts = new Date(2024, 0, 15).getTime();
    const out = formatRelative(ts);
    expect(out).toMatch(/^\d{4}-\d{2}-\d{2}$/);
  });
});

describe("inDateRange", () => {
  const now = new Date();
  const today = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();

  it("空范围或空时间戳放行", () => {
    expect(inDateRange(today, "")).toBe(true);
    expect(inDateRange(0, "today")).toBe(true);
  });

  it("today / yesterday 判定", () => {
    expect(inDateRange(today, "today")).toBe(true);
    expect(inDateRange(today - DAY, "today")).toBe(false);
    expect(inDateRange(today - DAY, "yesterday")).toBe(true);
  });

  it("7d / 30d 窗口包含当天", () => {
    expect(inDateRange(today, "7d")).toBe(true);
    expect(inDateRange(today, "30d")).toBe(true);
  });
});

describe("dateRangeBounds", () => {
  it("空范围返回空区间", () => {
    expect(dateRangeBounds("")).toEqual({ start: null, end: null });
  });

  it("today 为当天半开区间", () => {
    const b = dateRangeBounds("today");
    expect(b.start).not.toBeNull();
    expect(b.end).toBe((b.start as number) + DAY);
  });

  it("7d / 30d 上界为空（持续到现在之后）", () => {
    expect(dateRangeBounds("7d").end).toBeNull();
    expect(dateRangeBounds("30d").end).toBeNull();
  });
});
