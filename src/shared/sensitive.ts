/// 敏感条目判定：标签命中内置敏感名即视为敏感（与 TieZ 对齐）。
/// 敏感条目在列表打胶囊，详情默认隐藏正文，需眼睛切换 reveal。

export const SENSITIVE_TAG_NAMES = ["sensitive", "密码", "password"] as const;

export function isSensitiveTagName(name: string): boolean {
  const normalized = name.trim().toLowerCase();
  return SENSITIVE_TAG_NAMES.some((t) => t === normalized);
}

export function hasSensitiveTag(tags?: readonly string[]): boolean {
  return Boolean(tags?.some(isSensitiveTagName));
}
