/// 来源可执行文件 / 文件类型原生图标提取：
/// - exe 走 `ExtractIconExW`；文件类型走 `SHGetFileInfoW`（可按扩展名 `USEFILEATTRIBUTES`）。
/// 统一经 32 位 DIBSection → `DrawIconEx` → BGRA/RGBA 转换 → PNG 落盘缓存，返回磁盘绝对路径。
/// 非 Windows 平台恒返回 None。

#[cfg(windows)]
use std::collections::HashMap;
#[cfg(windows)]
use std::sync::{Mutex, OnceLock};
#[cfg(windows)]
use windows_sys::Win32::UI::WindowsAndMessaging::HICON;

#[cfg(windows)]
fn cache() -> &'static Mutex<HashMap<String, String>> {
    static CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// FNV-1a 64 哈希，用作缓存文件名（稳定、无需额外依赖）。
#[cfg(windows)]
fn fnv1a(s: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

/// 解析来源可执行文件图标，返回缓存 PNG 磁盘路径；失败返回 None。
pub fn resolve_app_icon(exe_path: Option<&str>, data_dir: &std::path::Path) -> Option<String> {
    #[cfg(not(windows))]
    {
        let _ = (exe_path, data_dir);
        None
    }
    #[cfg(windows)]
    {
        let path = exe_path?.trim().to_string();
        if path.is_empty() || !std::path::Path::new(&path).is_file() {
            return None;
        }

        if let Some(cached) = cache().lock().ok()?.get(&path).cloned() {
            return Some(cached);
        }

        let icons_dir = data_dir.join("icons");
        std::fs::create_dir_all(&icons_dir).ok()?;
        let png_path = icons_dir.join(format!("{}.png", fnv1a(&path)));

        if png_path.exists() {
            let out = png_path.to_str()?.to_string();
            let _ = cache().lock().ok()?.insert(path, out.clone());
            return Some(out);
        }

        let icon = unsafe { extract_executable_icon(&path)? };
        let bytes = unsafe { render_icon_png(icon) };
        let _ = unsafe { destroy_icon(icon) };
        let bytes = bytes?;

        std::fs::write(&png_path, bytes).ok()?;
        let out = png_path.to_str()?.to_string();
        let _ = cache().lock().ok()?.insert(path, out.clone());
        Some(out)
    }
}

/// 解析文件类型图标（关联程序图标），返回缓存 PNG 磁盘路径；失败返回 None。
/// 路径不存在时按扩展名匹配，复用同一扩展名的缓存。
pub fn resolve_file_icon(file_path: &str, data_dir: &std::path::Path) -> Option<String> {
    #[cfg(not(windows))]
    {
        let _ = (file_path, data_dir);
        None
    }
    #[cfg(windows)]
    {
        let raw = file_path.trim();
        if raw.is_empty() {
            return None;
        }
        let exists = std::path::Path::new(raw).exists();
        // 不存在时用扩展名作为缓存键，保证同扩展名共用一个图标
        let ext = std::path::Path::new(raw)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let key = if exists { raw.to_string() } else { format!("ext:{ext}") };

        if let Some(cached) = cache().lock().ok()?.get(&key).cloned() {
            return Some(cached);
        }

        let icons_dir = data_dir.join("icons");
        std::fs::create_dir_all(&icons_dir).ok()?;
        let png_path = icons_dir.join(format!("{}.png", fnv1a(&key)));
        if png_path.exists() {
            let out = png_path.to_str()?.to_string();
            let _ = cache().lock().ok()?.insert(key, out.clone());
            return Some(out);
        }

        let icon = unsafe { extract_file_icon(raw, exists)? };
        let bytes = unsafe { render_icon_png(icon) };
        let _ = unsafe { destroy_icon(icon) };
        let bytes = bytes?;

        std::fs::write(&png_path, bytes).ok()?;
        let out = png_path.to_str()?.to_string();
        let _ = cache().lock().ok()?.insert(key, out.clone());
        Some(out)
    }
}

/// 用 ExtractIconExW 提取可执行文件图标句柄。
#[cfg(windows)]
unsafe fn extract_executable_icon(exe_path: &str) -> Option<HICON> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ExtractIconExW;
    use windows_sys::Win32::UI::WindowsAndMessaging::DestroyIcon;

    let wide: Vec<u16> = std::ffi::OsStr::new(exe_path)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let mut large: HICON = std::ptr::null_mut();
    let mut small: HICON = std::ptr::null_mut();
    if ExtractIconExW(wide.as_ptr(), 0, &mut large, &mut small, 1) == 0 {
        return None;
    }

    let icon = if !small.is_null() { small } else { large };
    if icon.is_null() {
        if !small.is_null() {
            let _ = DestroyIcon(small);
        }
        if !large.is_null() {
            let _ = DestroyIcon(large);
        }
        return None;
    }

    if icon != small && !small.is_null() {
        let _ = DestroyIcon(small);
    }
    if icon != large && !large.is_null() {
        let _ = DestroyIcon(large);
    }
    Some(icon)
}

/// 用 SHGetFileInfoW 提取文件类型图标句柄；`exists` 为 false 时按扩展名查询。
#[cfg(windows)]
unsafe fn extract_file_icon(file_path: &str, exists: bool) -> Option<HICON> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::{
        SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGFI_USEFILEATTRIBUTES,
    };

    // FILE_ATTRIBUTE_NORMAL = 128；目录位由调用场景不涉及，这里按普通文件处理
    const FILE_ATTRIBUTE_NORMAL: u32 = 128;

    let wide: Vec<u16> = std::ffi::OsStr::new(file_path)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let mut flags = SHGFI_ICON | SHGFI_LARGEICON;
    if !exists {
        flags |= SHGFI_USEFILEATTRIBUTES;
    }

    let mut info = SHFILEINFOW {
        hIcon: std::ptr::null_mut(),
        iIcon: 0,
        dwAttributes: 0,
        szDisplayName: [0u16; 260],
        szTypeName: [0u16; 80],
    };

    let ok = SHGetFileInfoW(
        wide.as_ptr(),
        FILE_ATTRIBUTE_NORMAL,
        &mut info,
        std::mem::size_of::<SHFILEINFOW>() as u32,
        flags,
    );
    if ok == 0 || info.hIcon.is_null() {
        return None;
    }
    Some(info.hIcon)
}

#[cfg(windows)]
unsafe fn destroy_icon(icon: HICON) {
    use windows_sys::Win32::UI::WindowsAndMessaging::DestroyIcon;
    let _ = DestroyIcon(icon);
}

/// 用 GDI 把图标句柄绘制成 32 位 RGBA PNG 字节。
#[cfg(windows)]
unsafe fn render_icon_png(icon: HICON) -> Option<Vec<u8>> {
    use windows_sys::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject,
        BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ,
        RGBQUAD,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DrawIconEx, GetSystemMetrics, DI_NORMAL, SM_CXSMICON, SM_CYSMICON,
    };
    let width = GetSystemMetrics(SM_CXSMICON).max(16);
    let height = GetSystemMetrics(SM_CYSMICON).max(16);

    let bitmap_info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        },
        bmiColors: [RGBQUAD {
            rgbBlue: 0,
            rgbGreen: 0,
            rgbRed: 0,
            rgbReserved: 0,
        }],
    };

    let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
    let hdc: HDC = CreateCompatibleDC(std::ptr::null_mut());
    if hdc.is_null() {
        return None;
    }

    let hbmp: HBITMAP = CreateDIBSection(
        hdc,
        &bitmap_info,
        DIB_RGB_COLORS,
        &mut bits,
        std::ptr::null_mut(),
        0,
    );
    if hbmp.is_null() {
        let _ = DeleteDC(hdc);
        return None;
    }

    let old_bitmap: HGDIOBJ = SelectObject(hdc, hbmp);
    let result = (|| -> Option<Vec<u8>> {
        if bits.is_null() {
            return None;
        }
        if DrawIconEx(hdc, 0, 0, icon, width, height, 0, std::ptr::null_mut(), DI_NORMAL) == 0
        {
            return None;
        }

        let pixel_len = (width as usize) * (height as usize) * 4;
        let bgra = std::slice::from_raw_parts(bits as *const u8, pixel_len);
        let mut rgba = vec![0u8; pixel_len];
        for (src, dst) in bgra.chunks_exact(4).zip(rgba.chunks_exact_mut(4)) {
            dst[0] = src[2];
            dst[1] = src[1];
            dst[2] = src[0];
            dst[3] = src[3];
        }

        let image = image::RgbaImage::from_raw(width as u32, height as u32, rgba)?;
        let mut buf: Vec<u8> = Vec::new();
        image
            .write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Png)
            .ok()?;
        Some(buf)
    })();

    let _ = SelectObject(hdc, old_bitmap);
    let _ = DeleteObject(hbmp);
    let _ = DeleteDC(hdc);
    result
}
