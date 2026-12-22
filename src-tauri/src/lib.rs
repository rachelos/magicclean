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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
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