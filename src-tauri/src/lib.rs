mod admin;
mod app_icon;
mod autostart;
mod backup;
mod classify;
mod clipboard;
mod cleanup_policy;
mod collector;
mod commands;
mod crypto;
mod db;
mod elevated_autostart;
mod external;
mod hotkey;
mod import_history;
mod models;
mod lan;
mod lan_seal;
mod light;
mod memtrim;
mod notify;
mod ocr;
mod paste;
mod process;
mod quick;
mod settings;
mod state;
mod sticker;
mod themes;
mod tray;
mod video_thumb;
mod native_drag;
mod win_clipboard;

use crate::state::AppState;
use rusqlite::Connection;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tauri::Manager;
use window_vibrancy::apply_mica;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // 崩溃取证：把 panic 摘要追加写入数据目录 crash.log，同时保留默认输出。
    {
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let base = std::env::var("APPDATA")
                .map(|p| std::path::PathBuf::from(p).join("com.phraseperch.desktop"))
                .unwrap_or_else(|_| std::env::temp_dir());
            let _ = std::fs::create_dir_all(&base);
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(base.join("crash.log"))
            {
                let _ = writeln!(f, "[{}] {info}", models::now_millis());
            }
            prev(info);
        }));
    }

    // 异步运行时按需缩容：Tauri 默认按 CPU 核数起 worker（16 核机器就是 16 个线程 + 各自的
    // 栈与本地队列），而本项目的异步工作只有「局域网 HTTP/WS + 更新下载」这点量。
    // 固定 4 个 worker（blocking 池保留默认上限）足够，线程数直接少一截。
    // 注意：tauri 这里接的是 TokioHandle，运行时要活到进程结束，因此主动泄漏一个 Box。
    {
        if let Ok(rt) = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(4)
            .max_blocking_threads(32)
            .enable_all()
            .build()
        {
            tauri::async_runtime::set(rt.handle().clone());
            // 运行时要活到进程结束：句柄已交给 tauri，这里故意泄漏本体，进程退出时一并回收
            Box::leak(Box::new(rt));
        }
    }

    // 提权临时实例：识别建/删任务参数后执行动作并退出，不进入主界面。
    let argv: Vec<String> = std::env::args().collect();
    if let Some(action) = argv.iter().find(|a| {
        *a == "--install-elevated-autostart" || *a == "--uninstall-elevated-autostart"
    }) {
        let install = action == "--install-elevated-autostart";
        let _ = if install {
            elevated_autostart::inner::install()
        } else {
            elevated_autostart::inner::uninstall()
        };
        return;
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            tray::show_main(app);
        }))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let data_dir = app.path().app_data_dir().expect("app data dir");
            std::fs::create_dir_all(&data_dir).ok();

            let db_path = data_dir.join("phraseperch.db");
            let conn = Connection::open(db_path).expect("open database");
            db::tune(&conn).expect("tune database");
            db::init_db(&conn).expect("init database");

            let mut settings = settings::load(&data_dir);
            // 补本机设备标识：device_id 首次生成 uuid；device_name 取计算机名，持久化
            if settings.device_id.is_empty() {
                settings.device_id = uuid::Uuid::new_v4().simple().to_string();
            }
            if settings.device_name.is_empty() {
                settings.device_name = std::env::var("COMPUTERNAME")
                    .or_else(|_| std::env::var("HOSTNAME"))
                    .unwrap_or_else(|_| "本机".to_string());
            }
            let _ = settings::save(&data_dir, &settings);

            // 启动时清理超期的非置顶条目
            let now = models::now_millis();
            let _ = db::prune_expired(&conn, settings.cleanup_days, now);
            // 顺手清掉已到期的敏感条目（关机期间到期的那些）
            let _ = db::purge_ttl(&conn, now);

            let autostart_enabled = settings.autostart;
            let start_minimized = settings.start_minimized;
            let entry_enc = settings.encrypt_enabled;

            let state = Arc::new(AppState {
                db: Mutex::new(conn),
                data_dir: data_dir.clone(),
                settings: Mutex::new(settings),
                recent: Mutex::new(Vec::new()),
                last_snapshot: Mutex::new(None),
                memory_entries: Mutex::new(Vec::new()),
                queue: Mutex::new(Vec::new()),
                external: Mutex::new(HashMap::new()),
                secret: Mutex::new(None),
            });
            app.manage(state.clone());

            // 启动时清扫 files/ 下不被任何条目引用的回补副本与残留临时文件
            {
                let files_root = data_dir.join("files");
                let _ = std::fs::create_dir_all(&files_root);
                let conn = state.db.lock().unwrap();
                let _ = db::prune_files_orphans(&conn, &files_root);
                // 同时清理 images/ 与 thumbs/ 下不再被引用的孤儿缓存
                let _ = db::prune_image_cache(&conn, &data_dir);
            }
            // 后台清扫视频封面派生缓存（超期 / 超容量，最旧先删）
            {
                let data_dir_c = data_dir.clone();
                std::thread::spawn(move || video_thumb::prune_video_cache(&data_dir_c));
            }

            // 历史存量修正：把手机传来的哈希名文件改成可读名，并同步条目路径
            lan::migrate_hash_file_names(&state);

            // 启动时同步条目加密运行时槽：密钥待解锁后载入，条目开关按设置落盘值。
            crypto::sync_runtime(None, entry_enc);

            // 窗口毛玻璃（Mica）
            if let Some(window) = app.get_webview_window("main") {
                let _ = apply_mica(&window, None);
                // 无边框样式下显式保留可调整大小，确保边缘/四角可自由拖拽缩放
                let _ = window.set_resizable(true);
            }

            // 后台启动：默认隐藏主窗口，由托盘图标或全局热键唤起
            if start_minimized {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.hide();
                }
            }

            tray::setup(app.handle());
            hotkey::register_all(app.handle());
            // 空闲内存回收：主窗口隐藏一段时间后把工作集还给系统（含自家 WebView2 子进程）
            memtrim::spawn_idle_trim(app.handle().clone());

            // 启动时按设置同步开机自启项，保证重启后状态一致
            let _ = autostart::set_autostart(autostart_enabled);

            let handle = app.handle().clone();
            collector::spawn_collector(handle, state.clone());
            // 自动备份巡检：按设置间隔把条目与图片落一份，并轮转旧份
            backup::spawn_auto_backup(state.clone());
            light::spawn_light_watcher(app.handle().clone(), state.clone());
            // 局域网自启：发布档用 panic = "abort"（省下 unwind 表的体积），panic 无法被捕获。
            // 因此先把磁盘上的开关暂存为关闭，启动成功后再写回：即便本模块异常退出进程，
            // 下次启动也不会因为开关仍为 true 而反复崩溃，窗口总能打开。
            if state.settings.lock().map(|s| s.lan_enabled).unwrap_or(false) {
                if let Ok(mut s) = state.settings.lock() {
                    s.lan_enabled = false;
                    let _ = settings::save(&data_dir, &s);
                }
                let attempt = tauri::async_runtime::block_on(lan::lan_start(
                    app.handle().clone(),
                    state.clone(),
                ));
                match attempt {
                    Ok(_) => {
                        if let Ok(mut s) = state.settings.lock() {
                            s.lan_enabled = true;
                            let _ = settings::save(&data_dir, &s);
                        }
                    }
                    Err(err) => {
                        notify::show(
                            &state,
                            app.handle(),
                            "局域网互传未启动",
                            &format!("{err}；已自动关闭该开关，可在设置中重新开启。"),
                        );
                    }
                }
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_entries,
            commands::get_entry,
            commands::entry_ocr_text,
            commands::entry_ttl,
            commands::stats_overview,
            commands::delete_entry,
            commands::delete_entries,
            commands::clear_history,
            commands::merge_duplicates,
            commands::toggle_pin,
            commands::toggle_favorite,
            commands::update_pinned_order,
            commands::update_tags,
            commands::rename_tag,
            commands::update_content,
            commands::add_manual_entry,
            commands::save_entries_batch,
            commands::reveal_file,
            commands::update_note,
            commands::remove_tag,
            commands::list_tags,
            commands::add_tag,
            commands::get_settings,
            commands::save_settings,
            commands::export_settings,
            commands::export_settings_to_file,
            commands::import_settings,
            commands::import_settings_from_file,
            commands::copy_text,
            commands::hide_main_window,
            commands::set_window_pinned,
            commands::get_window_pinned,
            commands::save_entry_image,
            commands::copy_to_clipboard,
            commands::paste_entry,
            commands::queue_list,
            commands::queue_add,
            commands::queue_remove,
            commands::queue_clear,
            commands::queue_paste_next,
            commands::open_external,
            commands::open_external_url,
            commands::set_background,
            commands::get_update_status,
            commands::download_and_install,
            commands::import_history_db,
            commands::read_text_file_preview,
            commands::open_data_folder,
            commands::reset_settings,
            commands::cleanup_image_cache,
            backup::export_backup_to_file,
            backup::import_backup_from_file,
            backup::auto_backup_run,
            backup::auto_backup_open_dir,
            commands::export_entries_to_file,
            quick::quick_show,
            quick::quick_hide,
            sticker::open_sticker,
            sticker::close_sticker,
            sticker::save_sticker_geometry,
            sticker::save_sticker_image,
            sticker::list_stickers,
            sticker::focus_sticker,
            sticker::toggle_sticker_pin,
            sticker::close_all_stickers,
            lan::lan_status,
            lan::lan_start_command,
            lan::lan_stop_command,
            lan::lan_messages,
            lan::lan_clear_history,
            lan::lan_open_folder,
            lan::lan_send_text,
            lan::lan_send_file,
            lan::lan_pull_file,
            lan::lan_devices,
            lan::lan_local_addrs,
            lan::lan_peers,
            lan::lan_pair_open,
            lan::lan_pair_apply,
            video_thumb::get_video_thumbnail,
            native_drag::start_native_drag,
            admin::admin_status,
            admin::restart_as_admin_command,
            admin::elevated_autostart_set,
            clipboard::clipboard_history_command,
            clipboard::set_clipboard_history_command,
            clipboard::restart_explorer_command,
            commands::play_beep,
            themes::list_themes,
            themes::install_theme,
            themes::uninstall_theme,
            themes::get_installed_theme_css,
            crypto::encryption_status,
            crypto::setup_encryption,
            crypto::unlock,
            crypto::lock,
            crypto::change_encryption_password,
            crypto::reset_encryption,
        ])
        .run(tauri::generate_context!())
        .expect("启动 PhrasePerch 失败");
}
