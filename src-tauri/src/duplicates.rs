//! 重复文件查找：大小分组 → 部分哈希 → 完整哈希（两阶段，控制 IO 开销）
use crate::env::now_ms;
use crate::models::{DuplicateGroup, DupFile, ProgressEvent};
use rayon::prelude::*;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Read;
use std::sync::atomic::{AtomicU64, Ordering};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;
use tauri::{AppHandle, Emitter};

const PARTIAL_SIZE: u64 = 64 * 1024;
/// 最多参与完整哈希的文件数（性能保护）
const MAX_FULL_HASH_FILES: usize = 100_000;

fn mtime_ms(path: &Path) -> i64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// 递归并行收集超过阈值的全部文件 (size, path)（原每个 root 内部串行遍历）
fn collect_dir_par(dir: &Path, min_size: u64) -> Vec<(u64, PathBuf)> {
    let rd = match fs::read_dir(dir) {
        Ok(rd) => rd,
        Err(_) => return Vec::new(),
    };
    let mut files: Vec<(u64, PathBuf)> = Vec::new();
    let mut subdirs: Vec<PathBuf> = Vec::new();
    for entry in rd.flatten() {
        let ft = match entry.file_type() {
            Ok(f) => f,
            Err(_) => continue,
        };
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            subdirs.push(entry.path());
        } else if ft.is_file() {
            if let Ok(meta) = entry.metadata() {
                if meta.len() >= min_size {
                    files.push((meta.len(), entry.path()));
                }
            }
        }
    }
    if !subdirs.is_empty() {
        let sub: Vec<Vec<(u64, PathBuf)>> = subdirs
            .par_iter()
            .map(|d| collect_dir_par(d, min_size))
            .collect();
        files.extend(sub.into_iter().flatten());
    }
    files
}

/// 收集候选文件 (size, path)
fn collect_candidates(
    app: &AppHandle,
    roots: &[String],
    min_size: u64,
) -> Result<Vec<(u64, PathBuf)>, String> {
    let mut candidates = Vec::new();
    let root_list: Vec<PathBuf> = roots.iter().map(PathBuf::from).collect();
    let total = root_list.len() as u64;

    let per_root: Vec<Vec<(u64, PathBuf)>> = root_list
        .par_iter()
        .enumerate()
        .map(|(i, root)| {
            let _ = app.emit(
                "magicclean://progress",
                ProgressEvent {
                    phase: "dup-collect".into(),
                    current: i as u64,
                    total,
                    message: format!("正在收集文件：{}", root.display()),
                },
            );
            if !root.exists() {
                return Vec::new();
            }
            collect_dir_par(root, min_size)
        })
        .collect();

    for v in per_root {
        candidates.extend(v);
    }
    Ok(candidates)
}

fn partial_hash(path: &Path) -> Option<blake3::Hash> {
    let mut file = File::open(path).ok()?;
    let mut buf = vec![0u8; PARTIAL_SIZE as usize];
    let mut hasher = blake3::Hasher::new();
    // 读取至多 64KB（文件可能不足）
    let mut filled = 0usize;
    loop {
        match file.read(&mut buf[filled..]) {
            Ok(0) => break,
            Ok(n) => {
                filled += n;
                if filled == buf.len() {
                    break;
                }
            }
            Err(_) => return None,
        }
    }
    hasher.update(&buf[..filled]);
    Some(hasher.finalize())
}

fn full_hash(path: &Path) -> Option<blake3::Hash> {
    let mut file = File::open(path).ok()?;
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0u8; 1024 * 1024];
    loop {
        match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                hasher.update(&buf[..n]);
            }
            Err(_) => return None,
        }
    }
    Some(hasher.finalize())
}

/// 纯函数：按大小分组，返回 size -> paths（仅保留 >=2 的组）
pub fn group_by_size(candidates: &[(u64, PathBuf)]) -> BTreeMap<u64, Vec<PathBuf>> {
    let mut map: BTreeMap<u64, Vec<PathBuf>> = BTreeMap::new();
    for (size, path) in candidates {
        map.entry(*size).or_default().push(path.clone());
    }
    map.retain(|_, v| v.len() >= 2);
    map
}

/// 扫描重复文件
pub fn scan(
    app: &AppHandle,
    roots: Vec<String>,
    min_size_mb: u64,
    max_groups: u32,
) -> Result<Vec<DuplicateGroup>, String> {
    if roots.is_empty() {
        return Err("请至少选择一个扫描位置".into());
    }
    let min_size = min_size_mb.saturating_mul(1024 * 1024).max(1024);
    let started = now_ms();

    let candidates = collect_candidates(app, &roots, min_size)?;
    let size_groups = group_by_size(&candidates);

    let _ = app.emit(
        "magicclean://progress",
        ProgressEvent {
            phase: "dup-hash".into(),
            current: 0,
            total: 1,
            message: format!(
                "候选文件 {} 个，同大小组 {} 组，开始哈希比对…",
                candidates.len(),
                size_groups.len()
            ),
        },
    );

    // 阶段一：部分哈希（前 64KB）——所有同大小组展平为一批大并行
    //（原逐组串行、组内仅 2~5 个文件，并行度难以发挥）
    let to_partial: Vec<(u64, PathBuf)> = size_groups
        .iter()
        .flat_map(|(size, paths)| paths.iter().map(move |p| (*size, p.clone())))
        .collect();
    let hashed: Vec<(u64, blake3::Hash, PathBuf)> = to_partial
        .par_iter()
        .filter_map(|(size, p)| partial_hash(p).map(|h| (*size, h, p.clone())))
        .collect();
    let mut partial_groups: BTreeMap<(u64, String), Vec<PathBuf>> = BTreeMap::new();
    for (size, h, p) in hashed {
        partial_groups
            .entry((size, h.to_hex().to_string()))
            .or_default()
            .push(p);
    }
    partial_groups.retain(|_, v| v.len() >= 2);

    // 阶段二：完整哈希确认——同样展平，总量由预算控制，进度按文件数上报
    let to_full: Vec<(u64, PathBuf)> = partial_groups
        .iter()
        .flat_map(|((size, _phex), paths)| paths.iter().map(move |p| (*size, p.clone())))
        .take(MAX_FULL_HASH_FILES)
        .collect();
    let total_full = to_full.len() as u64;
    let done = AtomicU64::new(0);
    let hashed: Vec<(u64, blake3::Hash, PathBuf)> = to_full
        .par_iter()
        .filter_map(|(size, p)| {
            let n = done.fetch_add(1, Ordering::Relaxed);
            if n % 2000 == 1999 {
                let _ = app.emit(
                    "magicclean://progress",
                    ProgressEvent {
                        phase: "dup-hash".into(),
                        current: n + 1,
                        total: total_full,
                        message: format!("哈希比对中… {}/{} 个文件", n + 1, total_full),
                    },
                );
            }
            full_hash(p).map(|h| (*size, h, p.clone()))
        })
        .collect();
    let mut by_hash: BTreeMap<(u64, String), Vec<PathBuf>> = BTreeMap::new();
    for (size, h, p) in hashed {
        by_hash
            .entry((size, h.to_hex().to_string()))
            .or_default()
            .push(p);
    }
    let mut groups: Vec<DuplicateGroup> = Vec::new();
    for ((size, phex), ps) in by_hash {
        if ps.len() < 2 {
            continue;
        }
        let files: Vec<DupFile> = ps
            .iter()
            .map(|p| DupFile {
                path: p.to_string_lossy().to_string(),
                size,
                modified_ms: mtime_ms(p),
            })
            .collect();
        groups.push(DuplicateGroup {
            hash: phex,
            size,
            wasted: size.saturating_mul(files.len() as u64 - 1),
            files,
        });
    }

    groups.sort_by(|a, b| b.wasted.cmp(&a.wasted));
    groups.truncate(max_groups as usize);

    let _ = app.emit(
        "magicclean://progress",
        ProgressEvent {
            phase: "dup-hash".into(),
            current: total_full,
            total: total_full,
            message: format!("完成，用时 {} ms", now_ms() - started),
        },
    );
    Ok(groups)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_group_by_size() {
        use std::path::PathBuf;
        let candidates = vec![
            (100u64, PathBuf::from("a.txt")),
            (100, PathBuf::from("b.txt")),
            (200, PathBuf::from("c.txt")), // 单个，不成组
            (100, PathBuf::from("d.txt")),
        ];
        let groups = group_by_size(&candidates);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[&100].len(), 3);
    }
}