/**
 * 搜索框内联筛选：把 `tag:工作 type:图片 app:chrome 近7天` 这类前缀从关键词里摘出来，
 * 剩下的词仍按原来的「空格分词、全部命中」走。
 *
 * 设计取舍：解析结果不写回各个下拉的 state，而是作为「有效筛选」与下拉取并集（前缀优先）。
 * 这样清空搜索框就自动撤销前缀，不必再去同步两套状态。
 */

export interface ParsedQuery {
  /** 剩余自由关键词（小写、已拆词） */
  words: string[];
  /** 类型：text / image / file / link / code / otp / video / rich_text */
  type?: string;
  tag?: string;
  app?: string;
  /** 复用时间下拉的档位：today / yesterday / 7d / 30d */
  range?: string;
  /** 被识别成前缀的原始片段，供界面提示「这几段按语法解析了」 */
  tokens: string[];
}

const TYPE_ALIASES: Record<string, string> = {
  text: "text",
  文字: "text",
  文本: "text",
  image: "image",
  图片: "image",
  截图: "image",
  file: "file",
  文件: "file",
  link: "link",
  url: "link",
  链接: "link",
  code: "code",
  代码: "code",
  otp: "otp",
  验证码: "otp",
  video: "video",
  视频: "video",
  rich_text: "rich_text",
  rich: "rich_text",
  富文本: "rich_text",
};

const RANGE_ALIASES: Record<string, string> = {
  today: "today",
  今天: "today",
  今日: "today",
  yesterday: "yesterday",
  昨天: "yesterday",
  "7d": "7d",
  "7天": "7d",
  近7天: "7d",
  近七天: "7d",
  一周: "7d",
  近一周: "7d",
  "30d": "30d",
  "30天": "30d",
  近30天: "30d",
  近三十天: "30d",
  一月: "30d",
  近一月: "30d",
};

/** 前缀之外的空词表：单独输入时不该被当成关键词去搜。 */
export function parseQuery(raw: string): ParsedQuery {
  const out: ParsedQuery = { words: [], tokens: [] };
  const src = raw.trim();
  if (!src) return out;

  for (const token of src.split(/\s+/)) {
    if (!token) continue;
    const lower = token.toLowerCase();
    const colon = token.indexOf(":");

    if (colon > 0) {
      const key = lower.slice(0, colon);
      const value = token.slice(colon + 1).trim();
      if (value) {
        if (key === "tag" || key === "标签") {
          out.tag = value;
          out.tokens.push(token);
          continue;
        }
        if (key === "type" || key === "类型") {
          const mapped = TYPE_ALIASES[value.toLowerCase()];
          if (mapped) {
            out.type = mapped;
            out.tokens.push(token);
            continue;
          }
        }
        if (key === "app" || key === "来源" || key === "应用") {
          out.app = value;
          out.tokens.push(token);
          continue;
        }
      }
    }

    const range = RANGE_ALIASES[lower] ?? RANGE_ALIASES[token];
    if (range) {
      out.range = range;
      out.tokens.push(token);
      continue;
    }

    out.words.push(lower);
  }

  return out;
}

/** 搜索框为空时给一行语法提示，也让用户知道这些前缀存在。 */
export const SEARCH_SYNTAX_HINT = "tag: 类型: 来源: 近7天";
