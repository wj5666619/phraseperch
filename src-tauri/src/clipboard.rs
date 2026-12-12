//! 系统剪贴板历史开关（C2）。
//!
//! 写入当前用户（HKCU）注册表 `Software\Microsoft\Clipboard`，
//! 控制「剪贴板历史记录」与「跨设备剪贴板云同步」的系统开关。
//! 另提供重启资源管理器命令，使注册表改动即时生效。

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardHistoryStatus {
    /// 系统剪贴板历史记录是否开启。
    pub history_enabled: bool,
    /// 跨设备云剪贴板是否开启。
    pub cloud_enabled: bool,
}

#[cfg(windows)]
const CLIPBOARD_KEY: &str = r"Software\Microsoft\Clipboard";

/// 读取当前系统剪贴板历史 / 云同步开关；缺省视为开启（系统默认）。
#[cfg(windows)]
pub fn clipboard_history_status() -> ClipboardHistoryStatus {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    let hk = RegKey::predef(HKEY_CURRENT_USER);
    let (history, cloud) = hk
        .open_subkey(CLIPBOARD_KEY)
        .map(|k| {
            let history = k
                .get_value::<u32, _>("EnableClipboardHistory")
                .map(|v| v != 0)
                .unwrap_or(true);
            let cloud = k
                .get_value::<u32, _>("EnableCloudClipboard")
                .map(|v| v != 0)
                .unwrap_or(true);
            (history, cloud)
        })
        .unwrap_or((true, true));
    ClipboardHistoryStatus {
        history_enabled: history,
        cloud_enabled: cloud,
    }
}

#[cfg(not(windows))]
pub fn clipboard_history_status() -> ClipboardHistoryStatus {
    ClipboardHistoryStatus {
        history_enabled: true,
        cloud_enabled: true,
    }
}

/// 写入系统剪贴板历史 / 云同步开关。
#[cfg(windows)]
pub fn set_clipboard_history(enabled: bool) -> Result<(), String> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(CLIPBOARD_KEY)
        .map_err(|e| format!("打开剪贴板注册表项失败：{e}"))?;
    let value: u32 = if enabled { 1 } else { 0 };
    key.set_value("EnableClipboardHistory", &value)
        .map_err(|e| format!("写入剪贴板历史开关失败：{e}"))?;
    key.set_value("EnableCloudClipboard", &value)
        .map_err(|e| format!("写入云剪贴板开关失败：{e}"))?;
    Ok(())
}

#[cfg(not(windows))]
pub fn set_clipboard_history(_enabled: bool) -> Result<(), String> {
    Ok(())
}

/// 重启资源管理器（结束 explorer.exe 后重新拉起），使注册表改动即时生效。
#[cfg(windows)]
pub fn restart_explorer() -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    let _ = Command::new("cmd")
        .args(["/C", "taskkill /F /IM explorer.exe & start explorer.exe"])
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .spawn();
    Ok(())
}

#[cfg(not(windows))]
pub fn restart_explorer() -> Result<(), String> {
    Ok(())
}

/// 查询系统剪贴板历史开关状态。
#[tauri::command]
pub fn clipboard_history_command() -> ClipboardHistoryStatus {
    clipboard_history_status()
}

/// 写入系统剪贴板历史开关。
#[tauri::command]
pub fn set_clipboard_history_command(enabled: bool) -> Result<(), String> {
    set_clipboard_history(enabled)
}

/// 重启资源管理器。
#[tauri::command]
pub fn restart_explorer_command() -> Result<(), String> {
    restart_explorer()
}
