/**
 * 搜索历史：只存在本机 localStorage，不占数据库、不同步。
 * 最多保留 10 条，最新在前，重复查询提到最前。
 */

const KEY = "phraseperch.searchHistory.v1";
const MAX = 10;

export function loadSearchHistory(): string[] {
  try {
    const raw = window.localStorage.getItem(KEY);
    if (!raw) return [];
    const list = JSON.parse(raw);
    if (!Array.isArray(list)) return [];
    return list
      .filter((x): x is string => typeof x === "string" && x.trim() !== "")
      .slice(0, MAX);
  } catch {
    return [];
  }
}

/** 记一条查询；返回更新后的列表（调用方直接用返回值 setState 即可）。 */
export function pushSearchHistory(query: string, current?: string[]): string[] {
  const q = query.trim();
  const base = current ?? loadSearchHistory();
  if (!q) return base;
  const next = [q, ...base.filter((x) => x !== q)].slice(0, MAX);
  try {
    window.localStorage.setItem(KEY, JSON.stringify(next));
  } catch {
    /* 隐私模式写不进就只留内存态 */
  }
  return next;
}

export function clearSearchHistory(): string[] {
  try {
    window.localStorage.removeItem(KEY);
  } catch {
    /* 忽略 */
  }
  return [];
}
