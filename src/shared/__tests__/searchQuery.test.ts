import { describe, expect, it } from "vitest";
import { parseQuery } from "../searchQuery";

describe("parseQuery 搜索内联语法", () => {
  it("没有前缀时整串都当关键词", () => {
    const p = parseQuery("chrome 验证码");
    expect(p.words).toEqual(["chrome", "验证码"]);
    expect(p.type).toBeUndefined();
    expect(p.tag).toBeUndefined();
    expect(p.app).toBeUndefined();
    expect(p.range).toBeUndefined();
  });

  it("识别 tag / type / app 三个前缀并从词里摘掉", () => {
    const p = parseQuery("tag:工作 type:图片 app:chrome 报销");
    expect(p.tag).toBe("工作");
    expect(p.type).toBe("image");
    expect(p.app).toBe("chrome");
    expect(p.words).toEqual(["报销"]);
    expect(p.tokens).toHaveLength(3);
  });

  it("类型支持中文与英文别名", () => {
    expect(parseQuery("type:验证码").type).toBe("otp");
    expect(parseQuery("type:link").type).toBe("link");
    expect(parseQuery("类型:富文本").type).toBe("rich_text");
  });

  it("时间档位复用下拉的取值", () => {
    expect(parseQuery("近7天").range).toBe("7d");
    expect(parseQuery("近30天 report").range).toBe("30d");
    expect(parseQuery("today").range).toBe("today");
    expect(parseQuery("昨天").range).toBe("yesterday");
    expect(parseQuery("近7天 report").words).toEqual(["report"]);
  });

  it("未知前缀不当筛选，退回普通关键词", () => {
    const p = parseQuery("foo:bar type:nope");
    expect(p.words).toEqual(["foo:bar", "type:nope"]);
    expect(p.type).toBeUndefined();
  });

  it("空串与多余空白安全", () => {
    expect(parseQuery("   ").words).toEqual([]);
    expect(parseQuery(" tag:工作  ").tag).toBe("工作");
  });
});
