use crate::models::AppCleanupPolicy;
use regex::Regex;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

/// 用户策略里的 `/regex/` 模式没法静态化，但数量少、重复率极高：
/// 每条新采集的条目都要拿全部策略比一遍，不缓存就会把同一批模式反复编译。
fn compiled(pattern: &str) -> Option<Regex> {
    static CACHE: OnceLock<Mutex<HashMap<String, Option<Regex>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(hit) = cache.lock().unwrap().get(pattern) {
        return hit.clone();
    }
    let built = Regex::new(pattern).ok();
    let mut guard = cache.lock().unwrap();
    // 策略频繁改动时别让表无限长，超过阈值直接丢弃重建
    if guard.len() > 256 {
        guard.clear();
    }
    guard.insert(pattern.to_string(), built.clone());
    built
}

/// 从进程名/路径中提取归一化可执行名：取末段、小写、去掉 `.exe`。
fn exec_name(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    let segment = trimmed.rsplit(['\\', '/']).next().unwrap_or(trimmed).trim();
    if segment.is_empty() {
        return None;
    }
    let lower = segment.to_ascii_lowercase();
    let normalized = lower.strip_suffix(".exe").unwrap_or(&lower);
    if normalized.is_empty() {
        None
    } else {
        Some(normalized.to_string())
    }
}

/// `/regex/` 包裹时按正则匹配；否则返回 false。
fn regex_match(field: &str, pattern: &str) -> bool {
    let p = pattern.trim();
    if p.len() >= 2 && p.starts_with('/') && p.ends_with('/') {
        let re_str = &p[1..p.len() - 1];
        if let Some(re) = compiled(re_str) {
            return re.is_match(field);
        }
    }
    false
}

/// 单条策略是否命中当前来源与内容类型。
fn matches(
    policy: &AppCleanupPolicy,
    source_app: &str,
    source_path: Option<&str>,
    content_type: &str,
) -> bool {
    let action = policy.action.trim().to_ascii_lowercase();

    // clean 动作：仅在勾选的内容类型内生效；ignore 动作不限制类型。
    if action != "ignore" {
        if policy.content_types.is_empty() {
            return false;
        }
        if !policy
            .content_types
            .iter()
            .any(|k| k.eq_ignore_ascii_case(content_type))
        {
            return false;
        }
    }

    // 路径匹配：全路径忽略大小写相等、正则匹配、可执行名相等。
    let path = policy.app_path.trim();
    if !path.is_empty() {
        if let Some(sp) = source_path {
            let sp = sp.trim();
            if !sp.is_empty() {
                if path.eq_ignore_ascii_case(sp) {
                    return true;
                }
                if regex_match(sp, path) {
                    return true;
                }
                if let (Some(a), Some(b)) = (exec_name(path), exec_name(sp)) {
                    if a == b {
                        return true;
                    }
                }
            }
        }
    }

    // 名称匹配：程序名相等、正则匹配、可执行名相等（含路径末段）。
    let name = policy.app_name.trim();
    if !name.is_empty() {
        let sa = source_app.trim();
        if name.eq_ignore_ascii_case(sa) {
            return true;
        }
        if regex_match(sa, name) {
            return true;
        }
        if let (Some(a), Some(b)) = (exec_name(name), exec_name(sa)) {
            if a == b {
                return true;
            }
        }
        if let Some(sp) = source_path {
            if let (Some(a), Some(b)) = (exec_name(name), exec_name(sp)) {
                if a == b {
                    return true;
                }
            }
        }
    }

    false
}

/// 是否存在命中的 ignore 策略（不记录）。
pub fn should_ignore(
    policies: &[AppCleanupPolicy],
    source_app: &str,
    source_path: Option<&str>,
    content_type: &str,
) -> bool {
    policies.iter().any(|p| {
        p.enabled
            && p.action.trim().eq_ignore_ascii_case("ignore")
            && matches(p, source_app, source_path, content_type)
    })
}

/// 收集命中的 clean 策略附带的脱敏正则规则（去重、保序）。
pub fn cleanup_rules(
    policies: &[AppCleanupPolicy],
    source_app: &str,
    source_path: Option<&str>,
    content_type: &str,
) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for p in policies {
        if !p.enabled || !p.action.trim().eq_ignore_ascii_case("clean") {
            continue;
        }
        if !matches(p, source_app, source_path, content_type) {
            continue;
        }
        for rule in &p.cleanup_rules {
            let rule = rule.trim();
            if !rule.is_empty() && !out.iter().any(|r| r == rule) {
                out.push(rule.to_string());
            }
        }
    }
    out
}
