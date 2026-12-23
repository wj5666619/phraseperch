import { describe, it, expect } from "vitest";
import { normalizeQuery, matchesQuery, highlightParts } from "../utils/settingsSearch";

describe("normalizeQuery", () => {
  it("去首尾空白并合并中间空白", () => {
    expect(normalizeQuery("  热键   冲突 ")).toBe("热键 冲突");
  });

  it("全角空格也参与合并", () => {
    expect(normalizeQuery("热键\u3000冲突")).toBe("热键 冲突");
  });

  it("空查询返回空串", () => {
    expect(normalizeQuery("   ")).toBe("");
  });
});

describe("matchesQuery", () => {
  it("空查询视为全部命中", () => {
    expect(matchesQuery("任意标题", "任意描述", "")).toBe(true);
  });

  it("标题命中即算命中", () => {
    expect(matchesQuery("开机自启动", undefined, "自启动")).toBe(true);
  });

  it("描述命中也算命中", () => {
    expect(matchesQuery("记住上次窗口", "关闭后下次从这里继续", "下次")).toBe(true);
  });

  it("多词需全部命中，顺序不限", () => {
    expect(matchesQuery("全局热键", "按下唤起面板", "热键 面板")).toBe(true);
    expect(matchesQuery("全局热键", "按下唤起面板", "热键 局域网")).toBe(false);
  });

  it("大小写不敏感", () => {
    expect(matchesQuery("LAN 端口", undefined, "lan")).toBe(true);
  });
});

describe("highlightParts", () => {
  it("无查询时整段不高亮", () => {
    expect(highlightParts("局域网互传", "")).toEqual([{ text: "局域网互传", hit: false }]);
  });

  it("切出命中片段与普通片段", () => {
    const parts = highlightParts("局域网互传", "局域网");
    expect(parts).toEqual([
      { text: "局域网", hit: true },
      { text: "互传", hit: false },
    ]);
  });

  it("多次出现都会切出来", () => {
    const parts = highlightParts("热键与热键冲突", "热键");
    const hits = parts.filter((p) => p.hit).map((p) => p.text);
    expect(hits).toEqual(["热键", "热键"]);
    expect(parts.map((p) => p.text).join("")).toBe("热键与热键冲突");
  });

  it("重叠词合并为一个高亮段", () => {
    const parts = highlightParts("局域网端口", "局域网 网端");
    expect(parts.filter((p) => p.hit).map((p) => p.text)).toEqual(["局域网端"]);
  });

  it("未命中时原文完整返回", () => {
    const parts = highlightParts("关于", "端口");
    expect(parts).toEqual([{ text: "关于", hit: false }]);
  });
});
