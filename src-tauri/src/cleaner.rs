//! 清理引擎：删除文件/目录（直接删除或移入回收站），生成清理报告
use crate::env::{list_drives, now_ms, to_wide};
use crate::history;
use crate::junk::{all_rules, dir_stat};
use crate::models::{
    CategoryCleanStat, CleanOptions, CleanReport, CleanTarget, DriveSnapshot, ProgressEvent,
};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use tauri::{AppHandle, Emitter};

/// 删除单个目标；返回 Ok(实际释放字节) 或 Err
fn delete_one(path: &str, to_recycle: bool) -> Result<u64, String> {
    let p = Path::new(path);
    if !p.exists() && !p.symlink_metadata().is_ok() {
        return Err("路径不存在".into());
    }
    let size = if p.is_dir() { dir_stat(p).0 } else { p.metadata().map(|m| m.len()).unwrap_or(0) };

    if to_recycle {
        match recycle_delete(path) {
            Ok(()) => return Ok(size),
            Err(_) => {
                // 回收站失败（如路径过长/网络位置）时回退为直接删除
            }
        }
    }
    permanent_delete(p).map(|()| size)
}

fn permanent_delete(p: &Path) -> Result<(), String> {
    let meta = p.symlink_metadata().map_err(|e| e.to_string())?;
    if meta.is_file() || meta.is_symlink() {
        fs::remove_file(p).map_err(|e| e.to_string())?;
        return Ok(());
    }
    if meta.is_dir() {
        // 自底向上删除目录内容
        for entry in walkdir::WalkDir::new(p)
            .follow_links(false)
            .into_iter()
            .filter_map(|e| e.ok())
        {
            let path = entry.path();
            let ft = entry.file_type();
            if ft.is_dir() {
                let _ = fs::remove_dir(path);
            } else {
                let _ = fs::remove_file(path);
            }
        }
        fs::remove_dir(p).map_err(|e| e.to_string())?;
        return Ok(());
    }
    Err("不支持的类型".into())
}

/// SHFileOperationW 移入回收站
fn recycle_delete(path: &str) -> Result<(), String> {
    const FO_DELETE: u32 = 3;
    const FOF_SILENT: u32 = 0x0004;
    const FOF_NOCONFIRMATION: u32 = 0x0010;
    const FOF_ALLOWUNDO: u32 = 0x0040;
    const FOF_NOERRORUI: u32 = 0x0400;

    #[repr(C)]
    struct SHFILEOPSTRUCTW {
        hwnd: isize,
        w_func: u16,
        p_from: *mut u16,
        p_to: *mut u16,
        f_flags: u16,
        f_any_or_all: i32,
        h_name_or_file_display: *mut u8,
        lpsz_file_name: *mut u8,
        n_file_op: u32,
        n_aborted: i32,
        h_map_dialog: isize,
    }

    unsafe extern "system" {
        fn SHFileOperationW(op: *mut SHFILEOPSTRUCTW) -> i32;
    }

    // 路径需要双 null 结尾
    let mut from: Vec<u16> = to_wide(path);
    from.push(0);
    let mut op = SHFILEOPSTRUCTW {
        hwnd: 0,
        w_func: FO_DELETE as u16,
        p_from: from.as_mut_ptr(),
        p_to: std::ptr::null_mut(),
        f_flags: (FOF_SILENT | FOF_NOCONFIRMATION | FOF_ALLOWUNDO | FOF_NOERRORUI) as u16,
        f_any_or_all: 0,
        h_name_or_file_display: std::ptr::null_mut(),
        lpsz_file_name: std::ptr::null_mut(),
        n_file_op: 0,
        n_aborted: 0,
        h_map_dialog: 0,
    };
    let res = unsafe { SHFileOperationW(&mut op) };
    if res == 0 {
        Ok(())
    } else {
        Err(format!("SHFileOperationW failed: {res}"))
    }
}

/// 清空回收站（删除 $Recycle.Bin 下当前用户可访问的内容）
pub fn empty_recycle_bin(app: &AppHandle) -> (u64, u32, u32) {
    let mut freed: u64 = 0;
    let mut ok_count: u32 = 0;
    let mut fail: u32 = 0;
    for drive in list_drives() {
        if drive.kind != "local" {
            continue;
        }
        let bin = std::path::Path::new(&drive.mount).join("$Recycle.Bin");
        let entries = match fs::read_dir(&bin) {
            Ok(e) => e.collect::<Vec<_>>(),
            Err(_) => continue,
        };
        for entry in entries.into_iter().flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            // 只清理目录内容，保留 SID 目录本身
            if let Ok(inner) = fs::read_dir(&path) {
                for item in inner.flatten() {
                    let ip = item.path();
                    match delete_one(&ip.to_string_lossy(), false) {
                        Ok(s) => {
                            freed += s;
                            ok_count += 1;
                        }
                        Err(_) => fail += 1,
                    }
                }
            }
        }
    }
    let _ = app.emit(
        "magicclean://progress",
        ProgressEvent {
            phase: "clean".into(),
            current: 1,
            total: 1,
            message: "回收站已清空".into(),
        },
    );
    (freed, ok_count, fail)
}

/// 执行清理并写入历史记录
pub fn clean(
    app: &AppHandle,
    targets: Vec<CleanTarget>,
    options: CleanOptions,
) -> CleanReport {
    let started = now_ms();
    let total = targets.len() as u64;
    let mut freed: u64 = 0;
    let mut deleted: u32 = 0;
    let mut failed: u32 = 0;
    let mut cat_map: HashMap<String, CategoryCleanStat> = HashMap::new();

    let rules = all_rules();
    let mut recycle_items: Vec<CleanTarget> = Vec::new();

    for (i, target) in targets.iter().enumerate() {
        // 回收站是合成条目，单独处理
        if target.category_id == "recycle_bin" {
            recycle_items.push(target.clone());
            continue;
        }
        let name = rules
            .iter()
            .find(|r| r.id == target.category_id)
            .map(|r| r.name)
            .unwrap_or("未知类别")
            .to_string();

        let stat = cat_map
            .entry(target.category_id.clone())
            .or_insert_with(|| CategoryCleanStat {
                category_id: target.category_id.clone(),
                name,
                size: 0,
                count: 0,
                failed: 0,
            });

        match delete_one(&target.path, options.to_recycle_bin) {
            Ok(size) => {
                freed += size;
                stat.size += size;
                stat.count += 1;
                deleted += 1;
            }
            Err(_) => {
                stat.failed += 1;
                failed += 1;
            }
        }

        if i % 20 == 0 || i == targets.len() - 1 {
            let _ = app.emit(
                "magicclean://progress",
                ProgressEvent {
                    phase: "clean".into(),
                    current: (i + 1) as u64,
                    total,
                    message: format!("正在清理：{}", target.path),
                },
            );
        }
    }

    // 回收站统一处理
    if !recycle_items.is_empty() {
        let (rf, rc, rfail) = empty_recycle_bin(app);
        freed += rf;
        deleted += rc;
        failed += rfail;
        let stat = cat_map
            .entry("recycle_bin".to_string())
            .or_insert_with(|| CategoryCleanStat {
                category_id: "recycle_bin".to_string(),
                name: "回收站".to_string(),
                size: 0,
                count: 0,
                failed: 0,
            });
        stat.size += rf;
        stat.count += rc;
        stat.failed += rfail;
    }

    let finished = now_ms();
    let drives: Vec<DriveSnapshot> = list_drives()
        .iter()
        .map(|d| DriveSnapshot {
            mount: d.mount.clone(),
            free: d.free,
            total: d.total,
        })
        .collect();

    let mut categories: Vec<CategoryCleanStat> = cat_map.into_values().collect();
    categories.sort_by(|a, b| b.size.cmp(&a.size));

    let report = CleanReport {
        record_id: format!("rec-{}", finished),
        timestamp_ms: finished,
        duration_ms: (finished - started).max(0) as u64,
        freed_bytes: freed,
        deleted_count: deleted,
        failed_count: failed,
        to_recycle_bin: options.to_recycle_bin,
        categories,
        drives,
        note: if options.to_recycle_bin {
            "移入回收站（可恢复，回收站再次清空后真正释放）".into()
        } else {
            "直接删除（不可恢复）".into()
        },
    };

    history::save_record(app, &report);
    report
}