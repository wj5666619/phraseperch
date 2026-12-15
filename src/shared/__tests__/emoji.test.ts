import { describe, it, expect } from "vitest";
import { EMOJI_GROUPS, ALL_EMOJIS } from "../emoji";

describe("emoji 数据", () => {
  it("每个分组都有表情", () => {
    expect(EMOJI_GROUPS.length).toBeGreaterThan(0);
    for (const g of EMOJI_GROUPS) {
      expect(g.emojis.length).toBeGreaterThan(0);
    }
  });

  it("去重后集合与全量一致", () => {
    expect(ALL_EMOJIS.length).toBe(new Set(ALL_EMOJIS).size);
  });

  it("覆盖常用分组", () => {
    const keys = EMOJI_GROUPS.map((g) => g.key);
    expect(keys).toContain("smileys");
    expect(keys).toContain("gestures");
    expect(keys).toContain("hearts");
  });
});
