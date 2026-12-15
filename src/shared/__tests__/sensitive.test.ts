import { describe, it, expect } from "vitest";
import { isSensitiveTagName, hasSensitiveTag } from "../sensitive";

describe("isSensitiveTagName", () => {
  it("命中内置敏感名（大小写 / 空白归一）", () => {
    expect(isSensitiveTagName("password")).toBe(true);
    expect(isSensitiveTagName(" 密码 ")).toBe(true);
    expect(isSensitiveTagName("PASSWORD")).toBe(true);
  });

  it("普通标签不命中", () => {
    expect(isSensitiveTagName("工作")).toBe(false);
    expect(isSensitiveTagName("shopping")).toBe(false);
  });
});

describe("hasSensitiveTag", () => {
  it("任一标签命中即视为敏感", () => {
    expect(hasSensitiveTag(["日常", "password"])).toBe(true);
    expect(hasSensitiveTag(["日常", "工作"])).toBe(false);
  });

  it("空 / 缺省返回 false", () => {
    expect(hasSensitiveTag([])).toBe(false);
    expect(hasSensitiveTag(undefined)).toBe(false);
  });
});
