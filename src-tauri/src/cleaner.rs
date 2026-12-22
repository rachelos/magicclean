//! 删除引擎：回收站删除（失败回退直接删除）+ 清空回收站
use crate::env::format_size;
use crate::models::{
    CategoryCleanStat, CleanOptions, CleanReport, CleanTarget, DriveSnapshot, ProgressEvent,
};
use rayon::prelude::*;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(unix)]
use std::path::PathBuf;
use tauri::{AppHandle, Emitter};

#[cfg(windows)]
use crate::env::{list_drives, to_wide};
#[cfg(unix)]
use crate::env::now_ms;

/// 删除单个文件/目录：优先进回收站，失败回退直接删除
fn delete_one(path: &str, to_recycle: bool) -> Result<u64, String> {
    let p = Path::new(path);
    let size = fs::metadata(p).map(|m| m.len()).unwrap_or(0);
    if to_recycle {
        if recycle_delete(path).is_ok() {
            return Ok(size);
        }
    }
    if p.is_dir() {
        fs::remove_dir_all(p).map_err(|e| e.to_string())?;
    } else {
        fs::remove_file(p).map_err(|e| e.to_string())?;
    }
    Ok(size)
}

/// 移入回收站（Windows：Shell API）
#[cfg(windows)]
fn recycle_delete(path: &str) -> Result<(), String> {
    #[repr(C)]
    struct SHFILEOPSTRUCTW {
        hwnd: *mut std::ffi::c_void,
        wfunc: u16,
        pfrom: *mut u16,
        pto: *mut u16,
        fflags: u16,
        fanyways: u16,
        fremoved: u16,
        hnotify: *mut std::ffi::c_void,
        dwid: u32,
    }
    const FO_DELETE: u16 = 0x0003;
    const FOF_ALLOWUNDO: u16 = 0x0040;
    const FOF_NOCONFIRMATION: u16 = 0x0010;
    const FOF_SILENT: u16 = 0x0004;
    const FOF_NOERRORUI: u16 = 0x0400;

    unsafe extern "system" {
        fn SHFileOperationW(op: *const SHFILEOPSTRUCTW) -> i32;
    }

    let mut from = to_wide(path);
    from.push(0);
    let op = SHFILEOPSTRUCTW {
        hwnd: std::ptr::null_mut(),
        wfunc: FO_DELETE,
        pfrom: from.as_ptr() as *mut u16,
        pto: std::ptr::null_mut(),
        fflags: FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI,
        fanyways: 0,
        fremoved: 0,
        hnotify: std::ptr::null_mut(),
        dwid: 0,
    };
    let res = unsafe { SHFileOperationW(&op) };
    if res == 0 {
        Ok(())
    } else {
        Err(format!("SHFileOperationW failed: {res}"))
    }
}

/// 移入回收站（Unix：移动到用户回收站目录）
/// macOS → ~/.Trash；Linux → ~/.local/share/Trash（freedesktop 规范，附 .trashinfo）
#[cfg(unix)]
fn recycle_delete(path: &str) -> Result<(), String> {
    let p = Path::new(path);
    let name = p
        .file_name()
        .ok_or_else(|| "无法获取文件名".to_string())?
        .to_owned();
    let files_dir =
        crate::env::trash_files_dir().ok_or_else(|| "无法定位回收站目录".to_string())?;
    fs::create_dir_all(&files_dir).map_err(|e| e.to_string())?;
    let mut dest = files_dir.join(&name);
    if fs::symlink_metadata(&dest).is_ok() {
        // 重名：追加时间戳后缀
        let stem = Path::new(&name)
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "item".to_string());
        let ext = Path::new(&name)
            .extension()
            .map(|e| format!(".{}", e.to_string_lossy()))
            .unwrap_or_default();
        dest = files_dir.join(format!("{stem}-{}{ext}", now_ms()));
    }
    // 跨设备移动会失败，由调用方回退为直接删除
    fs::rename(p, &dest).map_err(|e| format!("移入回收站失败: {e}"))?;
    #[cfg(all(unix, not(target_os = "macos")))]
    write_trash_info(&dest, p);
    Ok(())
}

/// 写 Linux freedesktop Trash 元数据（尽力而为，失败不影响删除结果）
#[cfg(all(unix, not(target_os = "macos")))]
fn write_trash_info(dest: &Path, original: &Path) {
    let Some(info_dir) = crate::env::trash_info_dir() else {
        return;
    };
    if fs::create_dir_all(&info_dir).is_err() {
        return;
    }
    let Some(name) = dest.file_name().map(|n| n.to_string_lossy().to_string()) else {
        return;
    };
    let path_enc = uri_encode(&original.to_string_lossy());
    let content = format!(
        "[Trash Info]\nPath={path_enc}\nDeletionDate={}\n",
        iso_timestamp()
    );
    let _ = fs::write(info_dir.join(format!("{name}.trashinfo")), content);
}

/// URI 编码路径（保留字母数字与 / - . _ ~）
#[cfg(all(unix, not(target_os = "macos")))]
fn uri_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'.' | b'_' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// 当前 UTC 时间，Trash Info 格式（YYYY-MM-DDTHH:MM:SS）
#[cfg(all(unix, not(target_os = "macos")))]
fn iso_timestamp() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

/// 纪元天数 → 公历日期（Howard Hinnant civil_from_days 算法）
#[cfg(all(unix, not(target_os = "macos")))]
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 }; // [1, 12]
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// 清空回收站：返回 (释放字节, 成功数, 失败数)
#[cfg(windows)]
pub fn empty_recycle_bin(app: &AppHandle) -> (u64, u32, u32) {
    let mut freed = 0u64;
    let mut ok_count = 0u32;
    let mut fail = 0u32;
    for drive in list_drives() {
        let bin = std::path::Path::new(&drive.mount).join("$Recycle.Bin");
        let rd = match fs::read_dir(&bin) {
            Ok(rd) => rd,
            Err(_) => continue,
        };
        for entry in rd.flatten() {
            let path = entry.path();
            match delete_one(&path.to_string_lossy(), false) {
                Ok(s) => {
                    freed += s;
                    ok_count += 1;
                }
                Err(_) => fail += 1,
            }
        }
    }
    let _ = app.emit(
        "magicclean://progress",
        ProgressEvent {
            phase: "clean".into(),
            current: ok_count as u64,
            total: (ok_count + fail) as u64,
            message: if ok_count > 0 {
                format!("回收站已清空，释放 {}", format_size(freed))
            } else {
                "回收站已是空的".into()
            },
        },
    );
    (freed, ok_count, fail)
}

/// 清空回收站（Unix：清空用户回收站目录内容）
#[cfg(unix)]
pub fn empty_recycle_bin(app: &AppHandle) -> (u64, u32, u32) {
    let mut freed = 0u64;
    let mut ok_count = 0u32;
    let mut fail = 0u32;
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Some(d) = crate::env::trash_files_dir() {
        roots.push(d);
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    if let Some(d) = crate::env::trash_info_dir() {
        roots.push(d);
    }
    for root in roots {
        let rd = match fs::read_dir(&root) {
            Ok(rd) => rd,
            Err(_) => continue,
        };
        for entry in rd.flatten() {
            let path = entry.path();
            match delete_one(&path.to_string_lossy(), false) {
                Ok(s) => {
                    freed += s;
                    ok_count += 1;
                }
                Err(_) => fail += 1,
            }
        }
    }
    let _ = app.emit(
        "magicclean://progress",
        ProgressEvent {
            phase: "clean".into(),
            current: ok_count as u64,
            total: (ok_count + fail) as u64,
            message: if ok_count > 0 {
                format!("回收站已清空，释放 {}", format_size(freed))
            } else {
                "回收站已是空的".into()
            },
        },
    );
    (freed, ok_count, fail)
}

/// 执行清理：按类别分组并行删除，生成历史记录并持久化
pub fn clean(app: &AppHandle, targets: Vec<CleanTarget>, options: CleanOptions) -> CleanReport {
    let started = crate::env::now_ms();
    let to_recycle = options.to_recycle_bin;

    // 按类别分组（BTreeMap 保证输出顺序稳定）
    let mut grouped: BTreeMap<String, Vec<CleanTarget>> = BTreeMap::new();
    for t in &targets {
        grouped
            .entry(t.category_id.clone())
            .or_default()
            .push(t.clone());
    }
    let names: std::collections::HashMap<String, String> = crate::junk::category_meta()
        .into_iter()
        .map(|c| (c.id, c.name))
        .collect();

    let total_all = targets.len() as u64;
    let done = AtomicU64::new(0);
    let mut freed_bytes = 0u64;
    let mut deleted = 0u32;
    let mut failed = 0u32;
    let mut categories: Vec<CategoryCleanStat> = Vec::new();

    for (cid, items) in grouped {
        let name = names.get(&cid).cloned().unwrap_or_else(|| cid.clone());
        let (size, count, fail) = if cid == "recycle_bin" {
            // 回收站：扫描产生的是占位条目（"$RecycleBin"），需整站清空
            empty_recycle_bin(app)
        } else {
            let results: Vec<Result<u64, String>> = items
                .par_iter()
                .map(|t| {
                    let r = delete_one(&t.path, to_recycle);
                    let g = done.fetch_add(1, Ordering::Relaxed);
                    if g % 50 == 49 || g + 1 == total_all {
                        let _ = app.emit(
                            "magicclean://progress",
                            ProgressEvent {
                                phase: "clean".into(),
                                current: g + 1,
                                total: total_all,
                                message: format!("正在删除 {}/{}", g + 1, total_all),
                            },
                        );
                    }
                    r
                })
                .collect();
            let mut size = 0u64;
            let mut count = 0u32;
            let mut fail = 0u32;
            for r in results {
                match r {
                    Ok(s) => {
                        size += s;
                        count += 1;
                    }
                    Err(_) => fail += 1,
                }
            }
            (size, count, fail)
        };
        freed_bytes += size;
        deleted += count;
        failed += fail;
        categories.push(CategoryCleanStat {
            category_id: cid,
            name,
            size,
            count,
            failed: fail,
        });
    }

    let _ = app.emit(
        "magicclean://progress",
        ProgressEvent {
            phase: "clean".into(),
            current: total_all,
            total: total_all,
            message: format!("清理完成，释放 {}", format_size(freed_bytes)),
        },
    );

    let report = CleanReport {
        record_id: format!("r{}", started),
        timestamp_ms: started,
        duration_ms: (crate::env::now_ms() - started) as u64,
        freed_bytes,
        deleted_count: deleted,
        failed_count: failed,
        to_recycle_bin: to_recycle,
        categories,
        drives: drive_snapshot(),
        note: String::new(),
    };
    crate::history::save_record(app, &report);
    report
}

/// 磁盘剩余空间快照（写入清理报告，供历史对比）
fn drive_snapshot() -> Vec<DriveSnapshot> {
    crate::env::list_drives()
        .into_iter()
        .map(|d| DriveSnapshot {
            mount: d.mount,
            free: d.free,
            total: d.total,
        })
        .collect()
}