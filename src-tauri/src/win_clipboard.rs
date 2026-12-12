/// 原生 Win32 剪贴板读取：文件列表（CF_HDROP）与 HTML Format 快照。
///
/// arboard 只能取文本/图片，拿不到文件列表与富文本 HTML；这里直接走
/// Windows 剪贴板 API 补这两类。非 Windows 平台返回空。

#[cfg(windows)]
pub struct ClipboardCapture {
    /// 复制的文件/文件夹绝对路径列表
    pub files: Vec<String>,
    /// 剪贴板中的 HTML 快照（已剥离 CF_HTML 头部）
    pub html: Option<String>,
}

#[cfg(not(windows))]
pub struct ClipboardCapture {
    pub files: Vec<String>,
    pub html: Option<String>,
}

#[cfg(windows)]
pub fn capture() -> Option<ClipboardCapture> {
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, GetClipboardData, OpenClipboard, RegisterClipboardFormatW,
    };
    use windows_sys::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
    use windows_sys::Win32::System::Ole::CF_HDROP;
    use windows_sys::Win32::UI::Shell::DragQueryFileW;

    const MAX_PATH: usize = 32768;

    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return None;
        }

        let mut files: Vec<String> = Vec::new();

        // 文件列表（CF_HDROP）
        let hdrop: HANDLE = GetClipboardData(CF_HDROP as u32);
        if !hdrop.is_null() {
            let count = DragQueryFileW(hdrop, 0xFFFFFFFF, std::ptr::null_mut(), 0);
            for i in 0..count {
                let mut buf = [0u16; MAX_PATH];
                let n = DragQueryFileW(hdrop, i, buf.as_mut_ptr(), buf.len() as u32);
                if n > 0 {
                    files.push(String::from_utf16_lossy(&buf[..n as usize]));
                }
            }
        }

        // HTML Format（自定义剪贴板格式，名称固定 "HTML Format"）
        let fmt_name: Vec<u16> = "HTML Format\0".encode_utf16().collect();
        let fmt = RegisterClipboardFormatW(fmt_name.as_ptr());
        let mut html: Option<String> = None;
        if fmt != 0 {
            let h = GetClipboardData(fmt);
            if !h.is_null() {
                let size = GlobalSize(h);
                if size > 0 {
                    let lock = GlobalLock(h);
                    if !lock.is_null() {
                        let raw = std::slice::from_raw_parts(lock as *const u8, size);
                        let text = String::from_utf8_lossy(raw);
                        html = extract_html_body(text.trim_matches('\0'));
                    }
                    GlobalUnlock(h);
                }
            }
        }

        CloseClipboard();

        if files.is_empty() && html.is_none() {
            None
        } else {
            Some(ClipboardCapture { files, html })
        }
    }
}

#[cfg(not(windows))]
pub fn capture() -> Option<ClipboardCapture> {
    None
}

/// 原生写剪贴板文件列表（CF_HDROP），使文件可在资源管理器/其他应用中直接粘贴。
/// 非 Windows 返回 Ok(())（无操作）。
#[cfg(windows)]
pub fn set_files(files: &[String]) -> Result<(), String> {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    use windows_sys::Win32::System::Ole::CF_HDROP;
    use windows_sys::Win32::UI::Shell::DROPFILES;

    if files.is_empty() {
        return Ok(());
    }

    // 路径宽字符缓冲：每条以 \0 结尾，整体末尾再补一个 \0
    let mut wide: Vec<u16> = Vec::new();
    for f in files {
        wide.extend(f.encode_utf16());
        wide.push(0);
    }
    wide.push(0);
    let files_bytes = wide.len() * std::mem::size_of::<u16>();
    let alloc_size = std::mem::size_of::<DROPFILES>() + files_bytes;

    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return Err("打开剪贴板失败".to_string());
        }
        EmptyClipboard();

        let hmem = GlobalAlloc(GMEM_MOVEABLE, alloc_size);
        if hmem.is_null() {
            CloseClipboard();
            return Err("分配剪贴板内存失败".to_string());
        }

        let dst = GlobalLock(hmem) as *mut u8;
        if dst.is_null() {
            CloseClipboard();
            return Err("锁定剪贴板内存失败".to_string());
        }

        let drop = DROPFILES {
            pFiles: std::mem::size_of::<DROPFILES>() as u32,
            pt: POINT { x: 0, y: 0 },
            fNC: 0,
            fWide: 1,
        };
        std::ptr::copy_nonoverlapping(
            &drop as *const _ as *const u8,
            dst,
            std::mem::size_of::<DROPFILES>(),
        );
        std::ptr::copy_nonoverlapping(
            wide.as_ptr() as *const u8,
            dst.add(std::mem::size_of::<DROPFILES>()),
            files_bytes,
        );
        GlobalUnlock(hmem);

        SetClipboardData(CF_HDROP as u32, hmem);
        CloseClipboard();
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn set_files(_files: &[String]) -> Result<(), String> {
    Ok(())
}

/// 从 CF_HTML 报文头部解析 StartHTML/EndHTML 偏移，截取真正的 HTML 正文。
fn extract_html_body(raw: &str) -> Option<String> {
    fn field(s: &str, name: &str) -> Option<usize> {
        let line = s.lines().find(|l| l.trim_start().starts_with(name))?;
        let val = line.trim().split(':').nth(1)?.trim();
        usize::from_str_radix(val, 10).ok()
    }

    let start = field(raw, "StartHTML")?;
    let end = field(raw, "EndHTML")?;
    let bytes = raw.as_bytes();
    if end > start && end <= bytes.len() {
        Some(String::from_utf8_lossy(&bytes[start..end]).to_string())
    } else {
        None
    }
}
