import { describe, it, expect, beforeEach } from "vitest";
import { setTagOverrides, tagColor, tagStyle, TAG_PALETTE } from "../tagColor";

describe("tagColor", () => {
  beforeEach(() => setTagOverrides({}));

  it("同一标签多次取色一致", () => {
    expect(tagColor("工作")).toBe(tagColor("工作"));
  });

  it("配色落在调色板内", () => {
    expect(TAG_PALETTE).toContain(tagColor("购物"));
  });

  it("手工覆盖优先于哈希配色", () => {
    setTagOverrides({ 工作: "#123456" });
    expect(tagColor("工作")).toBe("#123456");
  });

  it("标签名归一为小写后匹配覆盖", () => {
    setTagOverrides({ secret: "#abcdef" });
    expect(tagColor("Secret")).toBe("#abcdef");
  });
});

describe("tagStyle", () => {
  it("生成主色 + 半透明底色 + 描边", () => {
    const style = tagStyle("工作");
    expect(style.color).toBe(tagColor("工作"));
    expect(style.backgroundColor).toMatch(/1f$/);
    expect(style.borderColor).toMatch(/38$/);
  });
});
