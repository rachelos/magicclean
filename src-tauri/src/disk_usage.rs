//! 磁盘占用分析：递归构建目录树（带节点预算与深度限制）
use crate::env::now_ms;
use crate::models::{ProgressEvent, UsageNode};
use rayon::prelude::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use tauri::{AppHandle, Emitter};

/// 每个目录节点最多保留的子节点数（树图可视化需要）
const MAX_CHILDREN_PER_NODE: usize = 24;

pub fn scan(
    app: &AppHandle,
    root: &str,
    max_depth: u32,
    max_nodes: u32,
) -> Result<UsageNode, String> {
    let root_path = Path::new(root);
    if !root_path.exists() {
        return Err(format!("路径不存在: {root}"));
    }
    let started = now_ms();
    let budget = AtomicUsize::new(max_nodes as usize);
    let counter = AtomicUsize::new(0);

    let root_meta = fs::metadata(root_path).map_err(|e| e.to_string())?;
    let root_name = root_path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| root.to_string());

    let node = if root_path.is_file() {
        UsageNode {
            name: root_name,
            path: root.to_string(),
            size: root_meta.len(),
            is_dir: false,
            children: vec![],
        }
    } else {
        build_dir(app, root_path, &root_name, max_depth, &budget, &counter)
    };

    let _ = app.emit(
        "magicclean://progress",
        ProgressEvent {
            phase: "usage".into(),
            current: 1,
            total: 1,
            message: format!("分析完成，用时 {} ms", now_ms() - started),
        },
    );
    Ok(node)
}

/// 认领一个节点预算名额；耗尽时返回 false（CAS 防止下溢）
fn claim_budget(budget: &AtomicUsize) -> bool {
    let mut cur = budget.load(Ordering::Relaxed);
    loop {
        if cur == 0 {
            return false;
        }
        match budget.compare_exchange_weak(cur, cur - 1, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => return true,
            Err(now) => cur = now,
        }
    }
}

fn build_dir(
    app: &AppHandle,
    path: &Path,
    name: &str,
    depth_left: u32,
    budget: &AtomicUsize,
    counter: &AtomicUsize,
) -> UsageNode {
    let n = counter.fetch_add(1, Ordering::Relaxed);
    if n % 200 == 0 {
        let _ = app.emit(
            "magicclean://progress",
            ProgressEvent {
                phase: "usage".into(),
                current: 0,
                total: 0,
                message: format!("正在分析：{}", path.display()),
            },
        );
    }

    let mut total_size: u64 = 0;

    if depth_left == 0 || budget.load(Ordering::Relaxed) == 0 {
        // 预算耗尽：只算大小不再展开
        let (size, _, _) = crate::junk::dir_stat(path);
        return UsageNode {
            name: name.to_string(),
            path: path.to_string_lossy().to_string(),
            size,
            is_dir: true,
            children: vec![],
        };
    }

    let entries: Vec<PathBuf> = match fs::read_dir(path) {
        Ok(rd) => rd.flatten().map(|e| e.path()).collect(),
        Err(_) => {
            return UsageNode {
                name: name.to_string(),
                path: path.to_string_lossy().to_string(),
                size: 0,
                is_dir: true,
                children: vec![],
            }
        }
    };

    // 并行统计每个子项
    let stats: Vec<(PathBuf, u64, bool)> = entries
        .par_iter()
        .map(|p| {
            let meta = fs::symlink_metadata(p).ok();
            let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
            let size = if is_dir {
                crate::junk::dir_stat(p).0
            } else {
                meta.as_ref().map(|m| m.len()).unwrap_or(0)
            };
            (p.clone(), size, is_dir)
        })
        .collect();

    for (_p, size, _is_dir) in &stats {
        total_size += size;
    }

    // 子项按大小排序，裁剪到预算内；展开并行化（原串行递归，只用单核）
    let mut sorted: Vec<(PathBuf, u64, bool)> = stats;
    sorted.sort_by(|a, b| b.1.cmp(&a.1));
    sorted.truncate(MAX_CHILDREN_PER_NODE);

    let children: Vec<UsageNode> = sorted
        .par_iter()
        .filter_map(|(p, size, is_dir)| {
            if !claim_budget(budget) {
                return None;
            }
            let child_name = p
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| p.to_string_lossy().to_string());
            let child = if *is_dir && depth_left > 1 {
                build_dir(app, p, &child_name, depth_left - 1, budget, counter)
            } else {
                UsageNode {
                    name: child_name,
                    path: p.to_string_lossy().to_string(),
                    size: *size,
                    is_dir: *is_dir,
                    children: vec![],
                }
            };
            Some(child)
        })
        .collect();

    UsageNode {
        name: name.to_string(),
        path: path.to_string_lossy().to_string(),
        size: total_size,
        is_dir: true,
        children,
    }
}