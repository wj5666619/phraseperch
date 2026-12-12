//! 空闲「轻量模式」窄口径首版。
//!
//! 开启后，主窗口隐藏超过设定空闲时长，后台线程裁剪一次进程工作集
//! （Windows `EmptyWorkingSet`），把驻留物理页换出以降低内存占用；
//! 剪贴板监听、热键、托盘与网络通道保持常驻。
//!
//! 范围裁剪：本版**不销毁/重建 WebView**，不释放前端 JS 堆；
//! TieZ 原版的页面卸载、窗口重建与 UI 握手机制后置高风险批次。

use crate::state::AppState;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager};

/// 主窗进入隐藏的墙钟时刻（毫秒）；0 = 当前视为可见。
static HIDDEN_SINCE_MS: AtomicU64 = AtomicU64::new(0);
/// 本隐藏周期是否已裁剪过工作集，避免重复裁剪。
static TRIMMED: AtomicBool = AtomicBool::new(false);

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

/// 裁剪当前进程工作集（Windows）；其他平台为空操作。
#[cfg(windows)]
fn trim_working_set() {
    unsafe {
        use windows_sys::Win32::System::ProcessStatus::EmptyWorkingSet;
        use windows_sys::Win32::System::Threading::GetCurrentProcess;
        let _ = EmptyWorkingSet(GetCurrentProcess());
    }
}

#[cfg(not(windows))]
fn trim_working_set() {}

/// 后台空闲巡检线程。
pub fn spawn_light_watcher(app: AppHandle, state: Arc<AppState>) {
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(30));

        let settings = state.settings.lock().unwrap().clone();
        if !settings.light_mode_enabled {
            continue;
        }

        let idle_ms = (settings.light_mode_idle_minutes.max(1) as u64)
            .saturating_mul(60_000);

        let visible = app
            .get_webview_window("main")
            .map(|w| w.is_visible().unwrap_or(true))
            .unwrap_or(true);

        if visible {
            HIDDEN_SINCE_MS.store(0, Ordering::Relaxed);
            TRIMMED.store(false, Ordering::Relaxed);
            continue;
        }

        let hidden_at = HIDDEN_SINCE_MS.load(Ordering::Relaxed);
        let hidden_at = if hidden_at == 0 {
            let now = now_ms();
            HIDDEN_SINCE_MS.store(now, Ordering::Relaxed);
            now
        } else {
            hidden_at
        };

        if TRIMMED.load(Ordering::Relaxed) {
            continue;
        }
        if now_ms().saturating_sub(hidden_at) < idle_ms {
            continue;
        }

        trim_working_set();
        TRIMMED.store(true, Ordering::Relaxed);
    });
}
