//! 管理员身份检测与提权重启（C1）。
//!
//! 仅 Windows 生效；其他平台为空实现，便于跨平台编译。

use serde::Serialize;

/// 自启与提权状态快照，供设置面板展示。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutostartStatus {
    /// 当前进程是否以提升（管理员）身份运行。
    pub is_admin: bool,
    /// 当前用户（HKCU）Run 键是否登记了本程序。
    pub hkcu: bool,
    /// 本机（HKLM）Run 键是否登记了本程序。
    pub hklm: bool,
    /// 任务计划程序中是否登记了提权（HighestAvailable）自启任务。
    pub task_installed: bool,
}

/// 当前进程是否以管理员身份运行。
#[cfg(windows)]
pub fn is_admin() -> bool {
    use windows_sys::Win32::UI::Shell::IsUserAnAdmin;
    unsafe { IsUserAnAdmin() != 0 }
}

#[cfg(not(windows))]
pub fn is_admin() -> bool {
    false
}

/// 读取指定 Run 键下是否存在本程序自启值。
#[cfg(windows)]
fn run_value_present(root: winreg::HKEY) -> bool {
    use winreg::RegKey;
    const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const VALUE_NAME: &str = "PhrasePerch";
    RegKey::predef(root)
        .open_subkey(RUN_KEY)
        .and_then(|k| k.get_value::<String, _>(VALUE_NAME))
        .is_ok()
}

#[cfg(windows)]
pub fn autostart_status() -> AutostartStatus {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    AutostartStatus {
        is_admin: is_admin(),
        hkcu: run_value_present(HKEY_CURRENT_USER),
        hklm: run_value_present(HKEY_LOCAL_MACHINE),
        task_installed: crate::elevated_autostart::inner::is_installed(),
    }
}

#[cfg(not(windows))]
pub fn autostart_status() -> AutostartStatus {
    AutostartStatus {
        is_admin: false,
        hkcu: false,
        hklm: false,
        task_installed: false,
    }
}

/// 以管理员身份重新启动本程序（ShellExecuteW + runas 触发 UAC），随后退出当前进程。
#[cfg(windows)]
pub fn restart_as_admin(app: &tauri::AppHandle) -> Result<(), String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe_wide: Vec<u16> = OsStr::new(&exe)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let runas: Vec<u16> = OsStr::new("runas")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    unsafe {
        let result = ShellExecuteW(
            std::ptr::null_mut() as HWND,
            runas.as_ptr(),
            exe_wide.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        );
        // ShellExecuteW 返回值 <= 32 视为失败（含用户取消 UAC）。
        if result.is_null() || result as usize <= 32 {
            return Err("提权启动失败或被取消".to_string());
        }
    }
    app.exit(0);
    Ok(())
}

#[cfg(not(windows))]
pub fn restart_as_admin(_app: &tauri::AppHandle) -> Result<(), String> {
    Ok(())
}

/// 查询自启与提权状态。
#[tauri::command]
pub fn admin_status() -> AutostartStatus {
    autostart_status()
}

/// 以管理员身份重启本程序。
#[tauri::command]
pub fn restart_as_admin_command(app: tauri::AppHandle) -> Result<(), String> {
    restart_as_admin(&app)
}

/// 登记 / 移除任务计划提权自启。已是管理员则直接操作；否则经 UAC 提权拉起临时实例执行。
#[tauri::command]
pub fn elevated_autostart_set(install: bool) -> Result<(), String> {
    if is_admin() {
        if install {
            crate::elevated_autostart::inner::install()
        } else {
            crate::elevated_autostart::inner::uninstall()
        }
    } else {
        crate::elevated_autostart::inner::run_elevated(install)
    }
}
