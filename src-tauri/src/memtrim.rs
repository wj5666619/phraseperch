//! 空闲内存回收。
//!
//! 界面常驻后，工作集（Working Set）里有大量一次性的渲染缓冲与解析产物：
//! 窗口收进托盘、贴边收起、最小化之后它们根本不会被再读到，却仍然占着物理内存。
//! 这里在「主窗口连续隐藏超过 2 分钟」时调用一次 EmptyWorkingSet：
//! - 主线自己（Rust 侧状态、日志缓冲等）；
//! - 自家 WebView2 子进程（renderer / gpu-process / utility），它们才是内存大头。
//!
//! EmptyWorkingSet 只把页面从工作集挪到 standby/页面文件，进程状态不丢、
//! 界面不会重建；下次呼出时按页缺页换回，代价是一次轻微的首帧延迟。

#[cfg(windows)]
pub fn trim_now() {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::ProcessStatus::K32EmptyWorkingSet;
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA,
    };

    unsafe {
        let _ = K32EmptyWorkingSet(GetCurrentProcess());

        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap.is_null() {
            return;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let self_pid = std::process::id();

        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                if entry.th32ParentProcessID == self_pid {
                    let len = entry
                        .szExeFile
                        .iter()
                        .position(|c| *c == 0)
                        .unwrap_or(entry.szExeFile.len());
                    let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
                    // 只管自家的 WebView2 子进程，绝不碰其它应用的进程
                    if name.eq_ignore_ascii_case("msedgewebview2.exe") {
                        let handle = OpenProcess(
                            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_QUOTA,
                            0,
                            entry.th32ProcessID,
                        );
                        if !handle.is_null() {
                            let _ = K32EmptyWorkingSet(handle);
                            let _ = CloseHandle(handle);
                        }
                    }
                }
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
}

#[cfg(not(windows))]
pub fn trim_now() {}

/// 后台守护：主窗口连续隐藏 2 分钟后回收一次工作集，重新可见则重新计时。
pub fn spawn_idle_trim(app: tauri::AppHandle) {
    use tauri::Manager;

    std::thread::spawn(move || {
        let mut hidden_ticks: u32 = 0;
        loop {
            std::thread::sleep(std::time::Duration::from_secs(60));
            let visible = app
                .get_webview_window("main")
                .and_then(|w| w.is_visible().ok())
                .unwrap_or(true);
            if visible {
                hidden_ticks = 0;
                continue;
            }
            hidden_ticks = hidden_ticks.saturating_add(1);
            if hidden_ticks >= 2 {
                trim_now();
            }
        }
    });
}
