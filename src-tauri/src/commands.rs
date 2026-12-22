//! Tauri 命令层：前端 IPC 入口
use crate::models::*;
use tauri::AppHandle;

#[tauri::command]
pub fn get_drive_overview() -> Vec<DriveInfo> {
    crate::env::list_drives()
}

#[tauri::command]
pub fn get_junk_categories() -> Vec<JunkCategory> {
    crate::junk::category_meta()
}

#[tauri::command]
pub async fn scan_junk(app: AppHandle, category_ids: Vec<String>) -> Result<JunkScanResult, String> {
    tauri::async_runtime::spawn_blocking(move || crate::junk::scan(&app, &category_ids))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn clean_junk(
    app: AppHandle,
    targets: Vec<CleanTarget>,
    options: CleanOptions,
) -> Result<CleanReport, String> {
    if targets.is_empty() {
        return Err("没有选中任何清理项".into());
    }
    tauri::async_runtime::spawn_blocking(move || crate::cleaner::clean(&app, targets, options))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn scan_large_files(
    app: AppHandle,
    root: String,
    min_size_mb: u64,
    limit: u32,
) -> Result<Vec<LargeFile>, String> {
    tauri::async_runtime::spawn_blocking(move || crate::large_files::scan(&app, &root, min_size_mb, limit))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn scan_duplicates(
    app: AppHandle,
    roots: Vec<String>,
    min_size_mb: u64,
    max_groups: u32,
) -> Result<Vec<DuplicateGroup>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        crate::duplicates::scan(&app, roots, min_size_mb, max_groups)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn scan_disk_usage(
    app: AppHandle,
    path: String,
    max_depth: u32,
    max_nodes: u32,
) -> Result<UsageNode, String> {
    tauri::async_runtime::spawn_blocking(move || crate::disk_usage::scan(&app, &path, max_depth, max_nodes))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn list_startup_items() -> Result<Vec<StartupItem>, String> {
    Ok(crate::startup::list())
}

#[tauri::command]
pub fn remove_startup_item(id: String) -> Result<(), String> {
    crate::startup::remove(&id)
}

/// 在文件管理器中定位（Windows 资源管理器 / macOS Finder / Linux 默认文件管理器）
#[tauri::command]
pub fn reveal_in_explorer(path: String) -> Result<(), String> {
    let p = std::path::Path::new(&path);
    if !p.exists() {
        return Err("路径不存在".into());
    }
    platform_reveal(p)
}

#[cfg(windows)]
fn platform_reveal(p: &std::path::Path) -> Result<(), String> {
    if p.is_dir() {
        std::process::Command::new("explorer")
            .arg(p)
            .spawn()
            .map_err(|e| e.to_string())?;
    } else {
        std::process::Command::new("explorer")
            .args(["/select,", p.to_str().unwrap_or("")])
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn platform_reveal(p: &std::path::Path) -> Result<(), String> {
    // open -R 在 Finder 中选中并高亮（文件与目录均适用）
    std::process::Command::new("open")
        .args(["-R", &p.to_string_lossy()])
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(all(unix, not(target_os = "macos")))]
fn platform_reveal(p: &std::path::Path) -> Result<(), String> {
    // 用系统默认文件管理器打开目标目录（文件则打开其所在目录）
    let target = if p.is_dir() {
        p.to_path_buf()
    } else {
        p.parent().unwrap_or(p).to_path_buf()
    };
    std::process::Command::new("xdg-open")
        .arg(&target)
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// 当前平台标识（windows / macos / linux），前端用于文案适配
#[tauri::command]
pub fn get_os() -> String {
    let os = if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    };
    os.to_string()
}

#[tauri::command]
pub fn list_history() -> Vec<CleanReport> {
    crate::history::list()
}

#[tauri::command]
pub fn compare_history(id_a: String, id_b: String) -> Result<HistoryDiff, String> {
    crate::history::compare(&id_a, &id_b)
}

#[tauri::command]
pub fn delete_history(record_id: String) -> bool {
    crate::history::delete(&record_id)
}

#[tauri::command]
pub fn clear_history() {
    crate::history::clear()
}

#[tauri::command]
pub fn get_app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}