//! 迷你快捷粘贴窗：全局热键唤出一个只有搜索框与结果列表的小窗，
//! 输入即筛、回车把这条件写进剪贴板并注入粘贴，然后自动隐藏。
//!
//! 这里只管窗口的显隐与定位；查询、粘贴都复用主窗同一套命令（`list_entries` / `paste_entry`），
//! 所以快捷窗不需要自己的数据库或状态。

use tauri::{AppHandle, Emitter, Manager, PhysicalPosition};

/// 唤出快捷窗：摆到光标所在显示器的中央偏上（多屏时跟着鼠标走），再显示并聚焦。
#[tauri::command]
pub fn quick_show(app: AppHandle) -> Result<(), String> {
    let win = app.get_webview_window("quick").ok_or("快捷窗未就绪")?;

    if let (Ok(cursor), Ok(size)) = (app.cursor_position(), win.outer_size()) {
        let mut target: Option<(i32, i32, i32, i32)> = None;
        if let Ok(monitors) = app.available_monitors() {
            for m in monitors {
                let p = m.position();
                let s = m.size();
                let (mx, my) = (p.x, p.y);
                let (mw, mh) = (s.width as i32, s.height as i32);
                if cursor.x >= mx as f64
                    && cursor.x < (mx + mw) as f64
                    && cursor.y >= my as f64
                    && cursor.y < (my + mh) as f64
                {
                    target = Some((mx, my, mw, mh));
                    break;
                }
            }
        }
        if let Some((mx, my, mw, mh)) = target {
            let x = mx + (mw - size.width as i32) / 2;
            let y = my + (mh - size.height as i32) / 3;
            let _ = win.set_position(PhysicalPosition::new(x, y));
        }
    }

    win.show().map_err(|e| e.to_string())?;
    win.set_focus().map_err(|e| e.to_string())?;
    // 每次唤出都让前端清空输入框并重新聚焦（窗口只是隐藏，DOM 还在）
    let _ = app.emit("quick-focus", ());
    Ok(())
}

/// 收起快捷窗（回车粘贴、Esc、失焦都会走到这里）。
#[tauri::command]
pub fn quick_hide(app: AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("quick") {
        let _ = win.hide();
    }
    Ok(())
}
