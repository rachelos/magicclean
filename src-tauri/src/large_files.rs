//! 大文件查找：并行遍历目录树，筛选超过阈值的大文件
use crate::env::now_ms;
use crate::models::{LargeFile, ProgressEvent};
use rayon::prelude::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;
use tauri::{AppHandle, Emitter};

fn mk_large(path: &Path, meta: &fs::Metadata) -> LargeFile {
    LargeFile {
        path: path.to_string_lossy().to_string(),
        size: meta.len(),
        modified_ms: meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0),
        extension: path
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default(),
    }
}

/// 递归并行遍历：当前目录的文件直接筛选，子目录分发到 rayon 线程池。
/// 原实现只按顶层目录切分，Users 这类大目录由单线程走完整棵树，负载严重不均
fn walk_dir_par(dir: &Path, min_size: u64) -> Vec<LargeFile> {
    let rd = match fs::read_dir(dir) {
        Ok(rd) => rd,
        Err(_) => return Vec::new(),
    };
    let mut files: Vec<LargeFile> = Vec::new();
    let mut subdirs: Vec<PathBuf> = Vec::new();
    for entry in rd.flatten() {
        let ft = match entry.file_type() {
            Ok(f) => f,
            Err(_) => continue,
        };
        if ft.is_symlink() {
            continue; // 不跟随符号链接/junction
        }
        if ft.is_dir() {
            subdirs.push(entry.path());
        } else if ft.is_file() {
            if let Ok(meta) = entry.metadata() {
                if meta.len() >= min_size {
                    files.push(mk_large(&entry.path(), &meta));
                }
            }
        }
    }
    if !subdirs.is_empty() {
        let sub: Vec<Vec<LargeFile>> = subdirs
            .par_iter()
            .map(|d| walk_dir_par(d, min_size))
            .collect();
        files.extend(sub.into_iter().flatten());
    }
    files
}

/// 扫描大文件
pub fn scan(
    app: &AppHandle,
    root: &str,
    min_size_mb: u64,
    limit: u32,
) -> Result<Vec<LargeFile>, String> {
    let root_path = Path::new(root);
    if !root_path.exists() {
        return Err(format!("路径不存在: {root}"));
    }
    let min_size = min_size_mb.saturating_mul(1024 * 1024).max(1);
    let started = now_ms();

    // 按顶层目录切分并行任务
    let top_dirs: Vec<PathBuf> = if root_path.is_file() {
        vec![root_path.to_path_buf()]
    } else {
        fs::read_dir(root_path)
            .map(|rd| rd.flatten().map(|e| e.path()).collect())
            .unwrap_or_else(|_| vec![root_path.to_path_buf()])
    };
    let total = top_dirs.len() as u64;

    let collected: Vec<Vec<LargeFile>> = top_dirs
        .par_iter()
        .enumerate()
        .map(|(i, dir)| {
            let _ = app.emit(
                "magicclean://progress",
                ProgressEvent {
                    phase: "large".into(),
                    current: i as u64,
                    total,
                    message: format!("正在扫描：{}", dir.display()),
                },
            );
            if dir.is_file() {
                // 单文件根或根目录下的文件项：直接检查
                return match fs::metadata(dir) {
                    Ok(m) if m.len() >= min_size => vec![mk_large(dir, &m)],
                    _ => Vec::new(),
                };
            }
            walk_dir_par(dir, min_size)
        })
        .collect();

    let mut all: Vec<LargeFile> = collected.into_iter().flatten().collect();
    all.sort_by(|a, b| b.size.cmp(&a.size));
    all.truncate(limit as usize);

    let _ = app.emit(
        "magicclean://progress",
        ProgressEvent {
            phase: "large".into(),
            current: total,
            total,
            message: format!("扫描完成，用时 {} ms", now_ms() - started),
        },
    );
    Ok(all)
}