//! 粘贴注入：按前台目标窗口感知解析组合键，并用 SendInput 注入。
//!
//! 对齐行为：auto 模式下识别控制台 / 常见 IM 与浏览器窗口，分别选择
//! Ctrl+Shift+V / Ctrl+V / Shift+Insert；注入前先释放可能残留的修饰键。
//! 仍为「写剪贴板 + 按键注入」链路，不直接向目标控件写文本。

use crate::process;

/// 按目标窗口解析实际注入的组合键。非 auto 的显式选择原样保留。
#[cfg(windows)]
pub fn resolve_paste_method(method: &str) -> String {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetClassNameW, GetForegroundWindow,
    };

    if method != "auto" {
        return method.to_string();
    }

    let mut resolved = "shift_insert";
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return resolved.to_string();
        }
        let mut class_buf = [0u16; 256];
        let class_len = GetClassNameW(hwnd, class_buf.as_mut_ptr(), 256);
        let class_name = if class_len > 0 {
            String::from_utf16_lossy(&class_buf[..class_len as usize])
        } else {
            String::new()
        };
        let app = process::foreground_process()
            .map(|(file, _)| file.to_lowercase())
            .unwrap_or_default();

        if class_name.contains("ConsoleWindowClass")
            || class_name.contains("CASCADIA_HOSTING_WINDOW_CLASS")
            || app.contains("windowsterminal")
        {
            resolved = "ctrl_shift_v";
        } else if class_name.contains("Chrome_WidgetWin")
            || app.contains("qq")
            || app.contains("telegram")
            || app.contains("wechat")
            || app.contains("weixin")
            || app.contains("txplatform")
        {
            resolved = "ctrl_v";
        }
    }
    resolved.to_string()
}

#[cfg(not(windows))]
pub fn resolve_paste_method(method: &str) -> String {
    method.to_string()
}

/// 用 SendInput 注入粘贴组合键。
#[cfg(windows)]
pub fn send_paste_input(method: &str) -> Result<(), String> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
        SendInput, VK_CONTROL, VK_INSERT, VK_LWIN, VK_MENU, VK_RWIN,
        VK_SHIFT, VK_V,
    };

    let resolved = resolve_paste_method(method);

    // 组合键序列：先按下全部修饰键与主键，再逆序抬起。
    let seq: &[u16] = match resolved.as_str() {
        "ctrl_v" => &[VK_CONTROL, VK_V],
        "shift_insert" => &[VK_SHIFT, VK_INSERT],
        "ctrl_shift_v" => &[VK_CONTROL, VK_SHIFT, VK_V],
        // 游戏模式提权注入暂未落地，回退 Ctrl+V。
        _ => &[VK_CONTROL, VK_V],
    };

    let make_input = |vk: u16, flags: u32| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };

    unsafe {
        // 先释放可能残留的 Win / Alt / Shift / Ctrl，避免修饰键卡住。
        let release_keys = [VK_LWIN, VK_RWIN, VK_MENU, VK_SHIFT, VK_CONTROL];
        let mut releases: Vec<INPUT> = release_keys
            .iter()
            .map(|vk| make_input(*vk, KEYEVENTF_KEYUP))
            .collect();
        SendInput(
            releases.len() as u32,
            releases.as_mut_ptr(),
            size_of::<INPUT>() as i32,
        );

        let mut inputs: Vec<INPUT> = seq
            .iter()
            .map(|vk| make_input(*vk, 0))
            .chain(seq.iter().rev().map(|vk| make_input(*vk, KEYEVENTF_KEYUP)))
            .collect();
        SendInput(
            inputs.len() as u32,
            inputs.as_mut_ptr(),
            size_of::<INPUT>() as i32,
        );
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn send_paste_input(_method: &str) -> Result<(), String> {
    Ok(())
}
