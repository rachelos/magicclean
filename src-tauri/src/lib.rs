//! MagicClean —— 系统垃圾清理与磁盘空间分析工具
//!
//! 架构学习自 MangoDisk（Tauri 2 + Rust 核心 + Web 前端，本机优先）：
//! - `models`    Rust <-> TS 共享数据契约
//! - `env`       跨平台环境工具（磁盘枚举、路径模板展开）
//! - `junk`      垃圾规则引擎与并行扫描
//! - `cleaner`   清理执行（直接删除 / 回收站）
//! - `history`   清理历史持久化与对比
//! - `large_files` / `duplicates` / `disk_usage` / `startup` 各功能引擎
//! - `commands`  Tauri IPC 命令层

pub mod cleaner;
pub mod commands;
pub mod disk_usage;
pub mod duplicates;
pub mod env;
pub mod history;
pub mod junk;
pub mod large_files;
pub mod models;
pub mod startup;

/// 恢复并聚焦主窗口（托盘左键 / 菜单「打开主界面」共用）
fn show_main_window(app: &tauri::AppHandle) {
    use tauri::Manager;
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
}

/// 系统托盘：左键单击恢复主窗口；右键菜单提供「打开主界面 / 退出」
fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem};
    use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

    let open_item = MenuItem::with_id(app, "open", "打开主界面", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open_item, &quit_item])?;

    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip("MagicClean")
        .menu(&menu)
        // 左键单击恢复窗口，右键才弹出菜单
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_main_window(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        });

    // 复用 tauri.conf.json 里配置的应用图标（tauri-build 编译期已解码嵌入）
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            use tauri::Manager;
            // 启动初始位置：屏幕居中（配置里不写 x/y 时系统默认放在左上角）
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.center();
            }
            setup_tray(app)?;
            Ok(())
        })
        // 点关闭按钮 = 隐藏到托盘而非退出（退出走托盘菜单「退出」），
        // 否则窗口销毁后托盘图标也随之消失，托盘失去意义
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let _ = window.hide();
                api.prevent_close();
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_drive_overview,
            commands::get_junk_categories,
            commands::scan_junk,
            commands::clean_junk,
            commands::scan_large_files,
            commands::scan_duplicates,
            commands::scan_disk_usage,
            commands::list_startup_items,
            commands::remove_startup_item,
            commands::reveal_in_explorer,
            commands::get_os,
            commands::list_history,
            commands::compare_history,
            commands::delete_history,
            commands::clear_history,
            commands::get_app_version,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}