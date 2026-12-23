//! 图片文字识别（OCR）进索引。
//!
//! 用系统自带的 Windows.Media.Ocr（离线、零外部依赖、中文系统自带语言包），
//! 由一段内联 PowerShell 脚本驱动：脚本把图片（必要时先放大，小字号是识别失败主因）
//! 交给 OCR 引擎，逐行输出文本；Rust 侧收文本、清洗、写回条目，让图片也能被关键词搜到。
//!
//! 三条设计约束：
//! 1. 不阻塞采集：识别排进单线程队列，剪贴板监听照常跑；
//! 2. 不引入明文风险：条目加密开启时整条链路跳过（否则图片文字会明文落库）；
//! 3. 单次识别有超时：引擎卡住也不会把队列永久占死。

use std::io::Read;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use tauri::Emitter;

use crate::state::AppState;

/// 内联脚本：落盘到数据目录后由 powershell.exe 执行。
/// 文件带 UTF-8 BOM（PowerShell 5.1 缺 BOM 会把中文注释读成乱码并解析失败）。
const SCRIPT: &str = include_str!("ocr/ocr.ps1");
const SCRIPT_NAME: &str = "ocr.ps1";
const OCR_TIMEOUT: Duration = Duration::from_secs(20);
/// 单条索引上限：够覆盖截图/票据/名片里的关键信息，又不至于把库撑大。
const MAX_CHARS: usize = 2000;

struct Job {
    app: tauri::AppHandle,
    state: Arc<AppState>,
    id: i64,
    path: String,
}

static QUEUE: OnceLock<Sender<Job>> = OnceLock::new();

/// 把一条图片条目排进识别队列（幂等初始化后台线程）。
pub fn enqueue(app: tauri::AppHandle, state: Arc<AppState>, id: i64, path: String) {
    let tx = QUEUE.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Job>();
        let _ = std::thread::Builder::new()
            .name("pp-ocr".to_string())
            .spawn(move || worker(rx));
        tx
    });
    let _ = tx.send(Job {
        app,
        state,
        id,
        path,
    });
}

fn worker(rx: Receiver<Job>) {
    for job in rx {
        let Some(raw) = recognize(&job.state, &job.path) else {
            continue;
        };
        let text = clean(&raw);
        if text.is_empty() {
            continue;
        }
        {
            let Ok(conn) = job.state.db.lock() else {
                continue;
            };
            if crate::db::set_ocr_text(&conn, job.id, &text).is_err() {
                continue;
            }
        }
        // 前端据此把「图片文字」补进当前条目，不用整表刷新
        let _ = job.app.emit(
            "entry-ocr",
            serde_json::json!({ "id": job.id, "text": text }),
        );
    }
}

/// 脚本落盘：版本变化（内容不同）时覆盖，避免升级后还跑旧脚本。
///
/// BOM 必须显式写出来：PowerShell 5.1 读无 BOM 的 UTF-8 脚本会按系统代码页解码，
/// 中文注释被打乱后直接报语法错。这里先去掉 `include_str!` 可能带出的 BOM 再补回一个，
/// 保证无论编译器怎么处理，落盘结果都恰好一个 BOM。
fn script_bytes() -> Vec<u8> {
    let text = SCRIPT.trim_start_matches('\u{feff}');
    let mut out = Vec::with_capacity(text.len() + 3);
    out.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
    out.extend_from_slice(text.as_bytes());
    out
}

fn script_path(data_dir: &std::path::Path) -> Option<PathBuf> {
    let path = data_dir.join(SCRIPT_NAME);
    let want = script_bytes();
    let same = std::fs::read(&path)
        .map(|old| old == want)
        .unwrap_or(false);
    if !same && std::fs::write(&path, &want).is_err() {
        return None;
    }
    Some(path)
}

fn recognize(state: &Arc<AppState>, image: &str) -> Option<String> {
    if !std::path::Path::new(image).is_file() {
        return None;
    }
    let script = script_path(&state.data_dir)?;
    let mut cmd = std::process::Command::new("powershell.exe");
    cmd.arg("-NoProfile")
        .arg("-NonInteractive")
        .arg("-ExecutionPolicy")
        .arg("Bypass")
        .arg("-File")
        .arg(&script)
        .arg("-Path")
        .arg(image)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = cmd.spawn().ok()?;
    // stdout 单独线程读，主线程只轮询退出状态，这样才能真正超时。
    let mut pipe = child.stdout.take()?;
    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = pipe.read_to_end(&mut buf);
        let _ = tx.send(buf);
    });

    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if start.elapsed() > OCR_TIMEOUT {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                std::thread::sleep(Duration::from_millis(40));
            }
            Err(_) => return None,
        }
    }
    let bytes = rx.recv_timeout(Duration::from_secs(2)).unwrap_or_default();
    if bytes.is_empty() {
        return None;
    }
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn is_cjk(c: char) -> bool {
    matches!(c as u32,
        0x3000..=0x303F   // 中文标点
        | 0x3400..=0x4DBF // 扩展 A
        | 0x4E00..=0x9FFF // 基本区
        | 0xF900..=0xFAFF // 兼容表意
        | 0xFF00..=0xFFEF // 全角
    )
}

/// 中文标点/全角符号本身没有检索价值（"《》"、"（）"），只有汉字/字母/数字才算内容。
fn is_word_char(c: char) -> bool {
    if c.is_alphanumeric() {
        return true;
    }
    matches!(c as u32,
        0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF
    )
}

/// OCR 对中文按字输出、字间插空格（"验 证 码"）。中文之间的空格一律去掉，
/// 英文/数字之间的空格保留，否则英文短语会被粘成一个词、反而搜不到。
fn squeeze(line: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::with_capacity(line.len());
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        if c == ' ' || c == '\u{3000}' || c == '\t' {
            let prev = out.chars().last();
            let next = chars[i + 1..].iter().find(|x| **x != ' ');
            if prev.map(is_cjk).unwrap_or(false) && next.map(|x| is_cjk(*x)).unwrap_or(false) {
                i += 1;
                continue;
            }
            if !out.is_empty() && !out.ends_with(' ') {
                out.push(' ');
            }
            i += 1;
            continue;
        }
        out.push(c);
        i += 1;
    }
    out.trim().to_string()
}

/// 清洗：逐行去空隙、丢纯符号行（OCR 常见噪声）、合并、限长。
pub fn clean(raw: &str) -> String {
    let mut out = String::new();
    for line in raw.lines() {
        let t = squeeze(line);
        if t.is_empty() {
            continue;
        }
        // 至少要有一个汉字/字母/数字，纯符号行（如 "| │ 《 》"）没有检索价值
        if !t.chars().any(is_word_char) {
            continue;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&t);
        if out.chars().count() >= MAX_CHARS {
            break;
        }
    }
    out.chars().take(MAX_CHARS).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn squeezes_spaces_between_chinese() {
        assert_eq!(squeeze("验 证 码"), "验证码");
        assert_eq!(squeeze("局 域 网 互 传"), "局域网互传");
    }

    #[test]
    fn keeps_spaces_inside_english() {
        assert_eq!(squeeze("Hello World"), "Hello World");
        assert_eq!(squeeze("chrome.exe 12 分 前"), "chrome.exe 12 分前");
    }

    #[test]
    fn drops_symbol_only_lines() {
        let cleaned = clean("验证码\n| │ 《 》\n834291");
        assert_eq!(cleaned, "验证码\n834291");
    }

    #[test]
    fn trims_and_limits() {
        let long = "字".repeat(3000);
        assert_eq!(clean(&long).chars().count(), MAX_CHARS);
        assert_eq!(clean("  \n \n"), "");
    }
}
