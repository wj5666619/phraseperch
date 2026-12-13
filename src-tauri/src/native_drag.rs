//! 从应用窗口把条目拖到其他程序（资源管理器 / 聊天应用 / 编辑器）的系统 OLE 拖拽源。
//!
//! WebView2 自带的 HTML5 拖拽不产生 `CF_HDROP`，文件条目拖出去没有文件落点；
//! 这里改为在主线程跑 `SHDoDragDrop`，由 Shell 交出它自己的数据对象：
//! 文件走 `CF_HDROP`，文本走 `CF_UNICODETEXT`（B 档再补 HTML Format）。

use base64::Engine;
use serde::Deserialize;
use tauri::{Emitter, Manager, WebviewWindow};
use windows::core::{w, HSTRING};
use windows::Win32::Foundation::{COLORREF, E_FAIL, GlobalFree, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Gdi::{
    CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
};
use windows::Win32::System::Com::{
    CoCreateInstance, IDataObject, CLSCTX_INPROC_SERVER, DVASPECT_CONTENT, FORMATETC,
    STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL,
};
use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GHND};
use windows::Win32::System::Ole::{IDropSource, DROPEFFECT_COPY, DROPEFFECT_NONE};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    IDragSourceHelper, ILFree, SHCreateDataObject, SHCreateShellItemArrayFromIDLists, SHDoDragDrop,
    SHParseDisplayName, BHID_DataObject, CLSID_DragDropHelper, SHDRAGIMAGE,
};
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetWindowRect};

const CF_UNICODETEXT: u16 = 13;

/// 拖拽结束后回传给页面的结果。
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct NativeDragEnded {
    accepted: bool,
    inside: bool,
}

/// 前端要带出的条目载荷与预览。
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
pub struct NativeDragRequest {
    pub files: Vec<String>,
    pub text: Option<String>,
    pub html: Option<String>,
    pub url: Option<String>,
    /// 拖拽徽章 PNG，base64 编码。
    pub preview: String,
    pub preview_width: f64,
    pub preview_height: f64,
    pub grab_x: f64,
    pub grab_y: f64,
    /// 预览绘制的像素点倍率。
    pub scale: f64,
}

/// 把本地路径解析成 Shell 项数组，再绑成 Shell 自己的数据对象（`CF_HDROP` 等格式）。
unsafe fn file_data_object(paths: &[&String]) -> windows::core::Result<IDataObject> {
    let mut pidls: Vec<*mut ITEMIDLIST> = Vec::new();
    for path in paths {
        let mut pidl = std::ptr::null_mut();
        if SHParseDisplayName(&HSTRING::from(path.as_str()), None, &mut pidl, 0, None).is_ok() {
            pidls.push(pidl);
        }
    }
    let result = if pidls.is_empty() {
        Err(E_FAIL.into())
    } else {
        let list: Vec<*const ITEMIDLIST> = pidls.iter().map(|pidl| *pidl as *const _).collect();
        SHCreateShellItemArrayFromIDLists(&list)
            .and_then(|items| items.BindToHandler(None, &BHID_DataObject))
    };
    for pidl in pidls {
        ILFree(Some(pidl));
    }
    result
}

/// 把字节写到 `object` 的指定剪贴板格式；写入成功后内存归数据对象所有。
unsafe fn set_hglobal(object: &IDataObject, format: u16, bytes: &[u8]) -> windows::core::Result<()> {
    let memory = GlobalAlloc(GHND, bytes.len())?;
    let target = GlobalLock(memory);
    if target.is_null() {
        let _ = GlobalFree(Some(memory));
        return Err(E_FAIL.into());
    }
    std::ptr::copy_nonoverlapping(bytes.as_ptr(), target as *mut u8, bytes.len());
    let _ = GlobalUnlock(memory);
    let format_etc = FORMATETC {
        cfFormat: format,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    let medium = STGMEDIUM {
        tymed: TYMED_HGLOBAL.0 as u32,
        u: STGMEDIUM_0 { hGlobal: memory },
        pUnkForRelease: std::mem::ManuallyDrop::new(None),
    };
    let result = object.SetData(&format_etc, &medium, true);
    if result.is_err() {
        let _ = GlobalFree(Some(memory));
    }
    result
}

/// 把 HTML 片段包成 Office 等应用识别的 CF_HTML 信封（偏移按 UTF-8 字节计）。
fn encode_cf_html(fragment: &str) -> String {
    let h_version = "Version:0.9";
    let h_start_html = "\r\nStartHTML:";
    let h_end_html = "\r\nEndHTML:";
    let h_start_frag = "\r\nStartFragment:";
    let h_end_frag = "\r\nEndFragment:";
    let c_start_frag = "\r\n<html>\r\n<body>\r\n<!--StartFragment-->\r\n";
    let c_end_frag = "\r\n<!--EndFragment-->\r\n</body>\r\n</html>";
    let h_len = h_version.len()
        + h_start_html.len()
        + 10
        + h_end_html.len()
        + 10
        + h_start_frag.len()
        + 10
        + h_end_frag.len()
        + 10;
    let n_start_html = h_len + 2;
    let n_start_frag = h_len + c_start_frag.len();
    let n_end_frag = n_start_frag + fragment.len();
    let n_end_html = n_end_frag + c_end_frag.len();
    format!(
        "{h_version}{h_start_html}{n_start_html:010}{h_end_html}{n_end_html:010}{h_start_frag}{n_start_frag:010}{h_end_frag}{n_end_frag:010}{c_start_frag}{fragment}{c_end_frag}"
    )
}

/// 纯文本数据对象：放 `CF_UNICODETEXT`；带 HTML 片段时再写 `HTML Format`。
unsafe fn text_data_object(text: &str, html: Option<&str>) -> windows::core::Result<IDataObject> {
    let object: IDataObject = SHCreateDataObject(None, None, None::<&IDataObject>)?;
    let wide: Vec<u8> = text
        .encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_le_bytes)
        .collect();
    set_hglobal(&object, CF_UNICODETEXT, &wide)?;
    if let Some(html) = html {
        let format = RegisterClipboardFormatW(w!("HTML Format"));
        if format != 0 {
            let mut bytes = encode_cf_html(html).into_bytes();
            bytes.push(0);
            let _ = set_hglobal(&object, format as u16, &bytes);
        }
    }
    Ok(object)
}

/// 把徽章 PNG 交给 Shell 作为拖拽预览图（premultiplied BGRA）。
unsafe fn set_drag_image(object: &IDataObject, png: &[u8], grab: POINT) -> Result<(), String> {
    let image = image::load_from_memory(png).map_err(|e| e.to_string())?.to_rgba8();
    let (width, height) = (image.width() as i32, image.height() as i32);
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = std::ptr::null_mut();
    let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)
        .map_err(|e| e.to_string())?;
    let target = std::slice::from_raw_parts_mut(bits as *mut u8, (width * height * 4) as usize);
    for (dst, src) in target.chunks_exact_mut(4).zip(image.pixels()) {
        let [r, g, b, a] = src.0;
        let premultiply = |c: u8| ((c as u16 * a as u16 + 127) / 255) as u8;
        dst.copy_from_slice(&[premultiply(b), premultiply(g), premultiply(r), a]);
    }
    let helper: IDragSourceHelper =
        CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER).map_err(|e| e.to_string())?;
    let drag_image = SHDRAGIMAGE {
        sizeDragImage: SIZE { cx: width, cy: height },
        ptOffset: grab,
        hbmpDragImage: bitmap,
        crColorKey: COLORREF(0xFFFF_FFFF),
    };
    if let Err(error) = helper.InitializeFromBitmap(&drag_image, object) {
        let _ = DeleteObject(bitmap.into());
        return Err(error.to_string());
    }
    Ok(())
}

unsafe fn run_drag(hwnd: HWND, request: &NativeDragRequest) -> Result<bool, String> {
    let files: Vec<&String> = request
        .files
        .iter()
        .filter(|path| std::path::Path::new(path).exists())
        .collect();
    let object = if !files.is_empty() {
        file_data_object(&files)
    } else if let Some(text) = request.text.as_deref().or(request.url.as_deref()) {
        text_data_object(text, request.html.as_deref())
    } else {
        return Err("nothing to drag".to_string());
    }
    .map_err(|e| e.to_string())?;

    if let Ok(png) = base64::engine::general_purpose::STANDARD.decode(request.preview.as_bytes()) {
        let scale = request.scale.max(1.0);
        let grab = POINT {
            x: (request.grab_x * scale).round() as i32,
            y: (request.grab_y * scale).round() as i32,
        };
        if let Err(error) = set_drag_image(&object, &png, grab) {
            eprintln!(">>> [DRAG] preview not set: {error}");
        }
    }

    let effect = SHDoDragDrop(Some(hwnd), &object, None::<&IDropSource>, DROPEFFECT_COPY)
        .map_err(|e| e.to_string())?;
    Ok(effect != DROPEFFECT_NONE)
}

fn pointer_inside(hwnd: HWND) -> bool {
    unsafe {
        let mut point = POINT::default();
        let mut rect = RECT::default();
        GetCursorPos(&mut point).is_ok()
            && GetWindowRect(hwnd, &mut rect).is_ok()
            && point.x >= rect.left
            && point.x < rect.right
            && point.y >= rect.top
            && point.y < rect.bottom
    }
}

/// 由主循环启动拖拽：Shell 的拖拽自带消息循环，若放在命令处理器里会阻塞 WebView2 请求。
pub fn start(window: &WebviewWindow, request: NativeDragRequest) -> Result<(), String> {
    let hwnd = HWND(window.hwnd().map_err(|e| e.to_string())?.0);
    let raw = hwnd.0 as isize;
    let app = window.app_handle().clone();
    window
        .run_on_main_thread(move || {
            let hwnd = HWND(raw as *mut core::ffi::c_void);
            let accepted = match unsafe { run_drag(hwnd, &request) } {
                Ok(accepted) => accepted,
                Err(error) => {
                    eprintln!(">>> [DRAG] native drag failed: {error}");
                    false
                }
            };
            let _ = app.emit(
                "native-drag-ended",
                NativeDragEnded { accepted, inside: pointer_inside(hwnd) },
            );
        })
        .map_err(|e| e.to_string())
}

/// Tauri 命令：从指定窗口发起一次系统拖拽，结束经 `native-drag-ended` 事件回传。
#[tauri::command]
pub fn start_native_drag(window: WebviewWindow, request: NativeDragRequest) -> Result<(), String> {
    start(&window, request)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offset(envelope: &str, key: &str) -> usize {
        let i = envelope.find(key).unwrap() + key.len();
        envelope[i..i + 10].parse().unwrap()
    }

    #[test]
    fn cf_html_offsets_enclose_fragment() {
        let fragment = "<p>Hello 你好</p>";
        let envelope = encode_cf_html(fragment);
        let start = offset(&envelope, "StartFragment:");
        let end = offset(&envelope, "EndFragment:");
        let body = &envelope.as_bytes()[start..end];
        assert_eq!(body, fragment.as_bytes());
    }

    #[test]
    fn cf_html_reports_zero_padded_offsets() {
        let envelope = encode_cf_html("x");
        for key in ["StartHTML:", "EndHTML:", "StartFragment:", "EndFragment:"] {
            let i = envelope.find(key).unwrap() + key.len();
            let digits = &envelope[i..i + 10];
            assert!(digits.chars().all(|c| c.is_ascii_digit()), "digits={digits}");
        }
    }
}
