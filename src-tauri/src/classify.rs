//! 本地规则分类与敏感信息脱敏：判定文本类型（链接 / 代码 / 普通文本），
//! 并按各项开关对手机、邮箱、身份证、密钥等做掩码处理。

use regex::Captures;
use regex::Regex;

/// 判断文本类型：链接 / 代码 / 普通文本
pub fn classify(text: &str) -> &'static str {
    let trimmed = text.trim();
    let url_re = Regex::new(r"^https?://[^\s]+$").unwrap();
    let www_re = Regex::new(r"^www\.[^\s]+$").unwrap();
    if url_re.is_match(trimmed) || www_re.is_match(trimmed) {
        return "link";
    }
    if looks_like_code(trimmed) {
        return "code";
    }
    "text"
}

/// 保守的代码特征判定：命中多个代码信号才判为代码，避免误伤普通文本
fn looks_like_code(text: &str) -> bool {
    let lines: Vec<&str> = text.lines().collect();
    let multi_line = lines.len() >= 2;

    let mut signals = 0;

    // 缩进行（4 空格或 Tab 开头）
    let indented = lines
        .iter()
        .filter(|l| l.starts_with("    ") || l.starts_with('\t'))
        .count();
    if indented > 0 {
        signals += 1;
    }
    // 花括号 / 分号 / 括号
    if text.contains('{') || text.contains('}') {
        signals += 1;
    }
    if text.contains(';') {
        signals += 1;
    }
    // 常见代码关键字
    let keywords = [
        "function", "const", "let", "var", "if ", "else", "for ", "while", "return",
        "import ", "def ", "class ", "export ", "pub ", "fn ", "=>", "//", "#include",
    ];
    if keywords.iter().any(|k| text.contains(k)) {
        signals += 1;
    }
    // 赋值/箭头表达式
    if Regex::new(r"[A-Za-z_]\w*\s*[:=]").unwrap().is_match(text) {
        signals += 1;
    }

    // 多行且至少 2 个信号，或单行且强信号（括号+关键字/分号）
    if multi_line && signals >= 2 {
        return true;
    }
    !multi_line && signals >= 3
}

/// 生成单行预览，超长截断
pub fn preview(text: &str, limit: usize) -> String {
    let single: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if single.chars().count() > limit {
        single.chars().take(limit).collect::<String>() + "…"
    } else {
        single
    }
}

/// 保留首尾若干字符，中间以 `*` 掩码；过短则原样返回。
fn keep_ends(s: &str, prefix: usize, suffix: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    let n = chars.len();
    if n <= prefix + suffix {
        return s.to_string();
    }
    let head: String = chars[..prefix].iter().collect();
    let tail: String = chars[n - suffix..].iter().collect();
    format!("{}{}{}", head, "*".repeat(n - prefix - suffix), tail)
}

/// 预览中的敏感信息脱敏；各类型可独立开关，customs 为追加的自定义正则。
#[allow(clippy::too_many_arguments)]
pub fn mask_sensitive(
    text: &str,
    phone: bool,
    email: bool,
    id: bool,
    mask_url: bool,
    secret: bool,
    password: bool,
    prefix: i32,
    suffix: i32,
    email_domain: bool,
    customs: &[String],
) -> String {
    let email_re = Regex::new(r"[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}").unwrap();
    // 手机号加数字边界，避免身份证/长编号中的连续片段被误判。
    let phone_re = Regex::new(r"(?<!\d)1[3-9]\d{9}(?!\d)").unwrap();
    // 身份证兼容 18 位与 15 位老号码。
    let id_re = Regex::new(r"\d{17}[\dXx]|\d{15}").unwrap();
    let url_re = Regex::new(r"https?://[^\s]+").unwrap();
    let secret_re = Regex::new(
        "(?i)\\b(password|passwd|pwd|secret|api[_-]?key|token)\\s*[:=]\\s*[\"']?([^\\s,;\"']+)[\"']?",
    )
    .unwrap();

    let prefix = prefix.clamp(0, 20) as usize;
    let suffix = suffix.clamp(0, 20) as usize;
    let mut out = text.to_string();

    if mask_url {
        out = url_re
            .replace_all(&out, |caps: &Captures| {
                let s = caps.get(0).unwrap().as_str();
                let mut parts = s.splitn(3, "://");
                let scheme = parts.next().unwrap_or("https");
                let rest = parts.next().unwrap_or("");
                let host = rest.split('/').next().unwrap_or("");
                if host.is_empty() {
                    s.to_string()
                } else {
                    format!("{}://{}/…", scheme, host)
                }
            })
            .into_owned();
    }

    if email {
        out = email_re
            .replace_all(&out, |caps: &Captures| {
                let s = caps.get(0).unwrap().as_str();
                let mut parts = s.split('@');
                let local = parts.next().unwrap_or("");
                let domain = parts.next().unwrap_or("");
                let masked_local = keep_ends(local, 1, 0);
                if email_domain {
                    format!("{}@{}", masked_local, domain)
                } else {
                    format!("{}@{}", masked_local, keep_ends(domain, 1, 0))
                }
            })
            .into_owned();
    }

    // 身份证先于手机号处理，避免 18 位证件号内的数字片段被手机号规则先匹配。
    if id {
        out = id_re
            .replace_all(&out, |caps: &Captures| {
                let s = caps.get(0).unwrap().as_str();
                format!("{}********{}", &s[..6], &s[s.len() - 4..])
            })
            .into_owned();
    }

    if phone {
        out = phone_re
            .replace_all(&out, |caps: &Captures| {
                let s = caps.get(0).unwrap().as_str();
                if s.len() == 11 {
                    format!("{}****-{}", &s[..3], &s[7..])
                } else {
                    s.to_string()
                }
            })
            .into_owned();
    }

    if secret || password {
        out = secret_re
            .replace_all(&out, |caps: &Captures| {
                let key = caps.get(1).unwrap().as_str();
                let val = caps.get(2).unwrap().as_str();
                let masked_val = keep_ends(val, prefix, suffix);
                format!("{}: {}", key, masked_val)
            })
            .into_owned();
    }

    for pat in customs {
        if pat.trim().is_empty() {
            continue;
        }
        if let Ok(re) = Regex::new(pat) {
            out = re.replace_all(&out, "***").into_owned();
        }
    }

    out
}
