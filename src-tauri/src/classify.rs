//! 本地规则分类与敏感信息脱敏：判定文本类型（链接 / 代码 / 普通文本），
//! 并按各项开关对手机、邮箱、身份证、密钥等做掩码处理。

use regex::Captures;
use regex::Regex;
use std::sync::OnceLock;

/// 正则编译一次就够：这些模式都是固定的。
///
/// 剪贴板每次采集都会走 classify + mask_sensitive，累计要编译 9 个模式；单次几十微秒，
/// 但导入历史或批量重算时是上千次调用，热路径上白白烧掉几百毫秒到数秒。
fn cached(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("内置正则必须可编译"))
}

static RE_URL_FULL: OnceLock<Regex> = OnceLock::new();
static RE_WWW_FULL: OnceLock<Regex> = OnceLock::new();
static RE_OTP_PURE: OnceLock<Regex> = OnceLock::new();
static RE_OTP_NEAR: OnceLock<Regex> = OnceLock::new();
static RE_ASSIGN: OnceLock<Regex> = OnceLock::new();
static RE_EMAIL: OnceLock<Regex> = OnceLock::new();
static RE_PHONE: OnceLock<Regex> = OnceLock::new();
static RE_ID: OnceLock<Regex> = OnceLock::new();
static RE_URL_ANY: OnceLock<Regex> = OnceLock::new();
static RE_SECRET: OnceLock<Regex> = OnceLock::new();

/// 判断文本类型：链接 / 代码 / 普通文本
pub fn classify(text: &str) -> &'static str {
    let trimmed = text.trim();
    let url_re = cached(&RE_URL_FULL, r"^https?://[^\s]+$");
    let www_re = cached(&RE_WWW_FULL, r"^www\.[^\s]+$");
    if looks_like_otp(trimmed) {
        return "otp";
    }
    if url_re.is_match(trimmed) || www_re.is_match(trimmed) {
        return "link";
    }
    if looks_like_code(trimmed) {
        return "code";
    }
    "text"
}

/// 验证码（OTP）特征判定：纯 6 位数字，或上下文含验证码类关键词且邻近 4–6 位数字。
/// 不读取系统通知，仅基于已有剪贴板内容识别。
pub fn looks_like_otp(text: &str) -> bool {
    let t = text.trim();
    if t.is_empty() {
        return false;
    }
    // 纯 6 位数字（允许空格/短横线分组：123 456、123-456）
    let plain: String = t.chars().filter(|c| !c.is_whitespace() && *c != '-').collect();
    if cached(&RE_OTP_PURE, r"^\d{6}$").is_match(&plain) {
        return true;
    }
    // 关键词命中 + 邻近 4–6 位数字
    let keywords = [
        "验证码", "动态码", "校验码", "一次性密码", "OTP", "otp", "verify code",
        "verification code", "security code",
    ];
    if keywords.iter().any(|k| t.contains(k)) {
        if cached(&RE_OTP_NEAR, r"\d{4,6}").is_match(t) {
            return true;
        }
    }
    false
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
    if cached(&RE_ASSIGN, r"[A-Za-z_]\w*\s*[:=]").is_match(text) {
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
    let email_re = cached(&RE_EMAIL, r"[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}");
    // 手机号加数字边界（regex 引擎不支持 look-around，在回调内判断前后字符），避免身份证/长编号中的连续片段被误判。
    let phone_re = cached(&RE_PHONE, r"1[3-9]\d{9}");
    // 身份证兼容 18 位与 15 位老号码。
    let id_re = cached(&RE_ID, r"\d{17}[\dXx]|\d{15}");
    let url_re = cached(&RE_URL_ANY, r"https?://[^\s]+");
    let secret_re = cached(
        &RE_SECRET,
        "(?i)\\b(password|passwd|pwd|secret|api[_-]?key|token)\\s*[:=]\\s*[\"']?([^\\s,;\"']+)[\"']?",
    );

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
                let m = caps.get(0).unwrap();
                let s = m.as_str();
                let digit_before = out[..m.start()].chars().last().map(|c| c.is_ascii_digit()).unwrap_or(false);
                let digit_after = out[m.end()..].chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false);
                if digit_before || digit_after {
                    s.to_string()
                } else {
                    format!("{}****-{}", &s[..3], &s[7..])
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phone_is_masked_with_boundaries() {
        let out = mask_sensitive(
            "电话 13812345678",
            true,
            false,
            false,
            false,
            false,
            false,
            3,
            4,
            false,
            &[],
        );
        assert!(out.contains("138****-5678"));
        assert!(!out.contains("13812345678"));
    }

    #[test]
    fn email_is_masked_local_and_domain() {
        let out = mask_sensitive(
            "邮箱 alice@example.com",
            false,
            true,
            false,
            false,
            false,
            false,
            1,
            0,
            false,
            &[],
        );
        assert!(out.contains("a****@e******"));
        assert!(!out.contains("alice@example.com"));
    }

    #[test]
    fn id_card_is_masked_keep_six_and_four() {
        let id = "11010119900307775X";
        let out = mask_sensitive(
            id,
            false,
            false,
            true,
            false,
            false,
            false,
            3,
            4,
            false,
            &[],
        );
        assert_eq!(out, format!("{}********{}", &id[..6], &id[id.len() - 4..]));
    }

    #[test]
    fn url_is_truncated_to_host() {
        let out = mask_sensitive(
            "https://example.com/a/b",
            false,
            false,
            false,
            true,
            false,
            false,
            3,
            4,
            false,
            &[],
        );
        assert_eq!(out, "https://example.com/…");
    }

    #[test]
    fn secret_value_is_masked_keep_ends() {
        let out = mask_sensitive(
            "password=abcdef123",
            false,
            false,
            false,
            false,
            true,
            false,
            3,
            4,
            false,
            &[],
        );
        assert!(out.starts_with("password: "));
        assert!(!out.contains("abcdef123"));
    }

    #[test]
    fn all_switches_off_keeps_text() {
        let raw = "电话 13812345678 邮箱 alice@example.com https://example.com";
        let out = mask_sensitive(raw, false, false, false, false, false, false, 3, 4, false, &[]);
        assert_eq!(out, raw);
    }

    #[test]
    fn custom_pattern_replaces_match() {
        let out = mask_sensitive(
            "订单 A12345 已发货",
            false,
            false,
            false,
            false,
            false,
            false,
            3,
            4,
            false,
            &[r"A\d+".to_string()],
        );
        assert!(out.contains("***"));
        assert!(!out.contains("A12345"));
    }

    #[test]
    fn otp_plain_six_digits_detected() {
        assert_eq!(classify("123456"), "otp");
        assert_eq!(classify("123 456"), "otp");
        assert_eq!(classify("123-456"), "otp");
    }

    #[test]
    fn otp_keyword_with_code_detected() {
        assert_eq!(classify("您的验证码 482913 有效期 5 分钟"), "otp");
        assert_eq!(classify("OTP: 7392"), "otp");
    }

    #[test]
    fn non_otp_not_classified() {
        assert_ne!(classify("13812345678"), "otp");
        assert_ne!(classify("今天气温 18 度"), "otp");
        assert_ne!(classify("https://example.com"), "otp");
    }
}
