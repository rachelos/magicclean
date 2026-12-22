//! 垃圾扫描引擎：规则定义 + 并行扫描
use crate::env::{expand_glob_dirs, glob_match, now_ms};
use crate::models::{CategoryStat, JunkCategory, JunkEntry, JunkScanResult, ProgressEvent};
use rayon::prelude::*;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};

/// 每个类别最多展示的条目数（UI 性能保护）
const MAX_SHOWN_ENTRIES: usize = 300;

/// 匹配器：描述一个垃圾位置如何枚举
#[derive(Clone, Debug)]
pub enum Matcher {
    /// dir 下所有直接子项（文件+目录），目录递归计算大小
    Children { dir: String },
    /// dir 下递归收集指定扩展名、且超过最小天数的文件
    Files {
        dir: String,
        exts: Vec<String>,
        min_age_days: Option<u32>,
    },
    /// dir 下直接子项中名称匹配 glob 的项
    Glob { dir: String, pattern: String },
}

#[derive(Clone, Debug)]
pub struct Rule {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub risk: &'static str,
    pub default_enabled: bool,
    pub matchers: Vec<Matcher>,
    /// 特殊类别（回收站）走专用逻辑
    pub special: bool,
}

/// 当前平台的全部扫描规则（回收站通用 + 平台专属规则）
pub fn all_rules() -> Vec<Rule> {
    let mut rules: Vec<Rule> = Vec::new();
    #[cfg(windows)]
    {
        rules.extend(windows_rules());
    }
    #[cfg(target_os = "macos")]
    {
        rules.extend(macos_rules());
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        rules.extend(linux_rules());
    }
    rules.push(recycle_bin_rule());
    rules
}

/// 回收站（特殊类别，扫描/清空逻辑按平台分支）
fn recycle_bin_rule() -> Rule {
    Rule {
        id: "recycle_bin",
        name: if cfg!(target_os = "macos") {
            "废纸篓"
        } else {
            "回收站"
        },
        description: "回收站/废纸篓中已删除的文件",
        risk: "safe",
        default_enabled: true,
        special: true,
        matchers: vec![],
    }
}

#[cfg(windows)]
fn windows_rules() -> Vec<Rule> {
    vec![
        Rule {
            id: "user_temp",
            name: "用户临时文件",
            description: "%TEMP% 目录下应用程序产生的临时文件与文件夹",
            risk: "safe",
            default_enabled: true,
            special: false,
            matchers: vec![Matcher::Children {
                dir: "%TEMP%".into(),
            }],
        },
        Rule {
            id: "system_temp",
            name: "系统临时文件",
            description: "Windows 系统目录下的临时文件（部分需要管理员权限）",
            risk: "low",
            default_enabled: true,
            special: false,
            matchers: vec![Matcher::Children {
                dir: "%SystemRoot%\\Temp".into(),
            }],
        },
        Rule {
            id: "windows_update_cache",
            name: "Windows 更新缓存",
            description: "系统更新 downloaded 的安装包缓存，更新完成后不再需要",
            risk: "low",
            default_enabled: true,
            special: false,
            matchers: vec![Matcher::Children {
                dir: "%SystemRoot%\\SoftwareDistribution\\Download".into(),
            }],
        },
        Rule {
            id: "prefetch",
            name: "预读取文件",
            description: "Prefetch 缓存（.pf），加速程序启动；清理后系统会重新生成",
            risk: "low",
            default_enabled: true,
            special: false,
            matchers: vec![Matcher::Files {
                dir: "%SystemRoot%\\Prefetch".into(),
                exts: vec!["pf".into()],
                min_age_days: None,
            }],
        },
        Rule {
            id: "browser_chrome_cache",
            name: "Chrome 浏览器缓存",
            description: "Chrome 各用户配置的网页缓存与代码缓存",
            risk: "safe",
            default_enabled: true,
            special: false,
            matchers: vec![
                Matcher::Children {
                    dir: "%LocalAppData%\\Google\\Chrome\\User Data\\*\\Cache".into(),
                },
                Matcher::Children {
                    dir: "%LocalAppData%\\Google\\Chrome\\User Data\\*\\Code Cache".into(),
                },
            ],
        },
        Rule {
            id: "browser_edge_cache",
            name: "Edge 浏览器缓存",
            description: "Edge 各用户配置的网页缓存与代码缓存",
            risk: "safe",
            default_enabled: true,
            special: false,
            matchers: vec![
                Matcher::Children {
                    dir: "%LocalAppData%\\Microsoft\\Edge\\User Data\\*\\Cache".into(),
                },
                Matcher::Children {
                    dir: "%LocalAppData%\\Microsoft\\Edge\\User Data\\*\\Code Cache".into(),
                },
            ],
        },
        Rule {
            id: "thumbnail_cache",
            name: "缩略图与图标缓存",
            description: "资源管理器生成的缩略图/图标缓存，清理后浏览图片时会重新生成",
            risk: "safe",
            default_enabled: true,
            special: false,
            matchers: vec![
                Matcher::Glob {
                    dir: "%LocalAppData%\\Microsoft\\Windows\\Explorer".into(),
                    pattern: "thumbcache_*.db".into(),
                },
                Matcher::Glob {
                    dir: "%LocalAppData%\\Microsoft\\Windows\\Explorer".into(),
                    pattern: "iconcache_*.db".into(),
                },
            ],
        },
        Rule {
            id: "shader_cache",
            name: "DirectX 着色器缓存",
            description: "显卡驱动的着色器编译缓存，清理后游戏/图形应用会重新生成",
            risk: "safe",
            default_enabled: true,
            special: false,
            matchers: vec![
                Matcher::Children {
                    dir: "%LocalAppData%\\D3DSCache".into(),
                },
                Matcher::Children {
                    dir: "%LocalAppData%\\NVIDIA\\DXCache".into(),
                },
                Matcher::Children {
                    dir: "%LocalAppData%\\NVIDIA Corporation\\DXCache".into(),
                },
                Matcher::Children {
                    dir: "%LocalAppData%\\AMD\\DxCache".into(),
                },
            ],
        },
        Rule {
            id: "crash_dumps",
            name: "崩溃转储文件",
            description: "程序崩溃时生成的 dump 与小内存转储，用于事后排查",
            risk: "low",
            default_enabled: true,
            special: false,
            matchers: vec![
                Matcher::Children {
                    dir: "%LocalAppData%\\CrashDumps".into(),
                },
                Matcher::Children {
                    dir: "%SystemRoot%\\Minidump".into(),
                },
                Matcher::Glob {
                    dir: "%SystemRoot%".into(),
                    pattern: "MEMORY.DMP".into(),
                },
            ],
        },
        Rule {
            id: "error_reports",
            name: "错误报告",
            description: "Windows 错误报告（WER）队列与归档",
            risk: "low",
            default_enabled: true,
            special: false,
            matchers: vec![
                Matcher::Children {
                    dir: "%ProgramData%\\Microsoft\\Windows\\WER\\ReportQueue".into(),
                },
                Matcher::Children {
                    dir: "%ProgramData%\\Microsoft\\Windows\\WER\\ReportArchive".into(),
                },
            ],
        },
        Rule {
            id: "system_logs",
            name: "系统日志与旧日志",
            description: "30 天前的系统日志、.old/.log 归档文件",
            risk: "low",
            default_enabled: false,
            special: false,
            matchers: vec![
                Matcher::Files {
                    dir: "%SystemRoot%\\Logs".into(),
                    exts: vec!["log".into(), "old".into()],
                    min_age_days: Some(30),
                },
                Matcher::Glob {
                    dir: "%SystemRoot%".into(),
                    pattern: "WindowsUpdate.log".into(),
                },
            ],
        },
        Rule {
            id: "delivery_optimization",
            name: "传递优化缓存",
            description: "Windows 更新点对点分发（DO）缓存文件",
            risk: "low",
            default_enabled: false,
            special: false,
            matchers: vec![Matcher::Children {
                dir: "%SystemRoot%\\ServiceProfiles\\NetworkService\\AppData\\Local\\Microsoft\\Windows\\DeliveryOptimization\\Cache".into(),
            }],
        },
        Rule {
            id: "windows_old",
            name: "Windows.old 旧系统",
            description: "系统升级保留的旧 Windows 安装目录，通常有数 GB 到数十 GB",
            risk: "low",
            default_enabled: false,
            special: false,
            matchers: vec![Matcher::Children {
                dir: "%SystemDrive%\\Windows.old".into(),
            }],
        },
        Rule {
            id: "dev_caches",
            name: "开发工具缓存",
            description: "npm / pip / Gradle / Yarn 等开发工具下载缓存",
            risk: "low",
            default_enabled: false,
            special: false,
            matchers: vec![
                Matcher::Children {
                    dir: "%LocalAppData%\\npm-cache".into(),
                },
                Matcher::Children {
                    dir: "%LocalAppData%\\pip\\Cache".into(),
                },
                Matcher::Children {
                    dir: "%UserProfile%\\.gradle\\caches".into(),
                },
                Matcher::Children {
                    dir: "%LocalAppData%\\Yarn\\Cache".into(),
                },
            ],
        },
    ]
}

/// macOS 专属规则
#[cfg(target_os = "macos")]
fn macos_rules() -> Vec<Rule> {
    vec![
        Rule {
            id: "user_cache",
            name: "应用缓存",
            description: "~/Library/Caches 下各应用的缓存文件",
            risk: "low",
            default_enabled: true,
            special: false,
            matchers: vec![Matcher::Children {
                dir: "$HOME/Library/Caches".into(),
            }],
        },
        Rule {
            id: "app_logs",
            name: "应用日志",
            description: "~/Library/Logs 下的应用日志文件",
            risk: "safe",
            default_enabled: true,
            special: false,
            matchers: vec![Matcher::Children {
                dir: "$HOME/Library/Logs".into(),
            }],
        },
        Rule {
            id: "xcode_derived_data",
            name: "Xcode 构建缓存",
            description: "DerivedData 构建中间产物，下次构建时自动生成",
            risk: "safe",
            default_enabled: true,
            special: false,
            matchers: vec![Matcher::Children {
                dir: "$HOME/Library/Developer/Xcode/DerivedData".into(),
            }],
        },
        Rule {
            id: "npm_cache",
            name: "npm 缓存",
            description: "~/.npm 中的 npm 下载缓存",
            risk: "safe",
            default_enabled: true,
            special: false,
            matchers: vec![Matcher::Children {
                dir: "$HOME/.npm".into(),
            }],
        },
        Rule {
            id: "ios_backup",
            name: "iOS 设备备份",
            description: "iOS 设备的本地备份（删除后不可恢复，请谨慎选择）",
            risk: "low",
            default_enabled: false,
            special: false,
            matchers: vec![Matcher::Children {
                dir: "$HOME/Library/Application Support/MobileSync/Backup".into(),
            }],
        },
    ]
}

/// Linux 专属规则
#[cfg(all(unix, not(target_os = "macos")))]
fn linux_rules() -> Vec<Rule> {
    vec![
        Rule {
            id: "user_cache",
            name: "用户缓存",
            description: "~/.cache 下的应用缓存（缩略图、字体缓存、pip/yarn 缓存等）",
            risk: "low",
            default_enabled: true,
            special: false,
            matchers: vec![Matcher::Children {
                dir: "$HOME/.cache".into(),
            }],
        },
        Rule {
            id: "npm_cache",
            name: "npm 缓存",
            description: "~/.npm 中的 npm 下载缓存",
            risk: "safe",
            default_enabled: true,
            special: false,
            matchers: vec![Matcher::Children {
                dir: "$HOME/.npm".into(),
            }],
        },
        Rule {
            id: "old_logs",
            name: "系统旧日志",
            description: "/var/log 下超过 7 天的轮转日志（.gz/.old/.1，需要读取权限）",
            risk: "low",
            default_enabled: false,
            special: false,
            matchers: vec![Matcher::Files {
                dir: "/var/log".into(),
                exts: vec!["gz".into(), "old".into(), "1".into()],
                min_age_days: Some(7),
            }],
        },
    ]
}

pub fn category_meta() -> Vec<JunkCategory> {
    all_rules()
        .iter()
        .map(|r| JunkCategory {
            id: r.id.to_string(),
            name: r.name.to_string(),
            description: r.description.to_string(),
            risk: r.risk.to_string(),
            default_enabled: r.default_enabled,
        })
        .collect()
}

/// 递归计算目录大小，返回 (总字节, 文件数, 直接子项数)
pub fn dir_stat(path: &Path) -> (u64, u64, u32) {
    let meta = match fs::metadata(path) {
        Ok(m) => m,
        Err(_) => return (0, 0, 0),
    };
    if meta.is_file() {
        return (meta.len(), 1, 0);
    }
    if !meta.is_dir() {
        return (0, 0, 0);
    }
    dir_stat_dir(path)
}

/// 并行递归统计目录大小：file_type 来自枚举缓存（Windows 上零额外系统调用），
/// 子目录分发到 rayon 线程池（嵌套调用共享同一池，自动工作窃取）
fn dir_stat_dir(path: &Path) -> (u64, u64, u32) {
    let rd = match fs::read_dir(path) {
        Ok(rd) => rd,
        Err(_) => return (0, 0, 0),
    };
    let mut jobs: Vec<(PathBuf, fs::FileType)> = Vec::new();
    for entry in rd.flatten() {
        if let Ok(ft) = entry.file_type() {
            jobs.push((entry.path(), ft));
        }
    }
    // 元组未实现 Sum，先收集再串行汇总
    let parts: Vec<(u64, u64)> = jobs
        .par_iter()
        .with_min_len(4)
        .map(|(p, ft)| {
            if ft.is_dir() {
                let (b, f, _) = dir_stat(p);
                (b, f)
            } else if ft.is_file() {
                (fs::metadata(p).map(|m| m.len()).unwrap_or(0), 1)
            } else {
                (0, 0)
            }
        })
        .collect();
    let (bytes, files) = parts.into_iter().fold((0, 0), |(b, f), (b2, f2)| (b + b2, f + f2));
    (bytes, files, jobs.len() as u32)
}

fn mtime_from(meta: &fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// 并行统计一批路径的大小/修改时间/是否目录；每项仅 1 次元数据系统调用（原实现 3 次）
fn stat_jobs(jobs: &[PathBuf]) -> Vec<(u64, u64, u32, PathBuf, i64, bool)> {
    jobs.par_iter()
        .map(|path| {
            let meta = fs::metadata(path).ok();
            let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
            let modified_ms = meta.as_ref().map(mtime_from).unwrap_or(0);
            let (size, files, children) = if is_dir {
                dir_stat_dir(path)
            } else {
                (meta.as_ref().map(|m| m.len()).unwrap_or(0), 1, 0)
            };
            (size, files, children, path.clone(), modified_ms, is_dir)
        })
        .collect()
}

/// 扫描指定类别，返回统计与条目
fn scan_rule(rule: &Rule) -> CategoryStat {
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut entries: Vec<JunkEntry> = Vec::new();
    let mut total_size: u64 = 0;
    let mut total_files: u64 = 0;

    for matcher in &rule.matchers {
        match matcher {
            Matcher::Children { dir } => {
                for base in expand_glob_dirs(dir) {
                    let rd = match fs::read_dir(&base) {
                        Ok(rd) => rd,
                        Err(_) => continue,
                    };
                    // 先枚举+去重，再并行统计大小（原逐项串行，是 %TEMP% 等大目录的主要耗时点）
                    let mut jobs: Vec<PathBuf> = Vec::new();
                    for entry in rd.flatten() {
                        let path = entry.path();
                        if seen.insert(path.clone()) {
                            jobs.push(path);
                        }
                    }
                    for (size, files, children, path, modified_ms, is_dir) in stat_jobs(&jobs) {
                        total_size += size;
                        total_files += files.max(1);
                        entries.push(JunkEntry {
                            path: path.to_string_lossy().to_string(),
                            size,
                            modified_ms,
                            is_dir,
                            children,
                        });
                    }
                }
            }
            Matcher::Files {
                dir,
                exts,
                min_age_days,
            } => {
                for base in expand_glob_dirs(dir) {
                    let walker = walkdir::WalkDir::new(&base)
                        .follow_links(false)
                        .into_iter()
                        .filter_entry(|e| {
                            // 不进入 reparse point，防止 junction 死循环
                            !e.file_type().is_symlink()
                        });
                    for entry in walker.flatten() {
                        if !entry.file_type().is_file() {
                            continue;
                        }
                        let path = entry.path();
                        let ext = path
                            .extension()
                            .map(|e| e.to_string_lossy().to_lowercase())
                            .unwrap_or_default();
                        if !exts.iter().any(|e| *e == ext) {
                            continue;
                        }
                        // 单次 metadata 同时取大小与修改时间（原每文件 3 次系统调用）
                        let meta = match entry.metadata() {
                            Ok(m) => m,
                            Err(_) => continue,
                        };
                        if let Some(days) = min_age_days {
                            let older = meta
                                .modified()
                                .ok()
                                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                                .map(|d| {
                                    Duration::from_secs(d.as_secs())
                                        > Duration::from_secs(*days as u64 * 86400)
                                })
                                .unwrap_or(false);
                            if !older {
                                continue;
                            }
                        }
                        if !seen.insert(path.to_path_buf()) {
                            continue;
                        }
                        let size = meta.len();
                        total_size += size;
                        total_files += 1;
                        entries.push(JunkEntry {
                            path: path.to_string_lossy().to_string(),
                            size,
                            modified_ms: mtime_from(&meta),
                            is_dir: false,
                            children: 0,
                        });
                    }
                }
            }
            Matcher::Glob { dir, pattern } => {
                let pat_lower = pattern.to_lowercase();
                for base in expand_glob_dirs(dir) {
                    let rd = match fs::read_dir(&base) {
                        Ok(rd) => rd,
                        Err(_) => continue,
                    };
                    let mut jobs: Vec<PathBuf> = Vec::new();
                    for entry in rd.flatten() {
                        let name = entry.file_name().to_string_lossy().to_lowercase();
                        if !glob_match(&pat_lower, &name) {
                            continue;
                        }
                        let path = entry.path();
                        if seen.insert(path.clone()) {
                            jobs.push(path);
                        }
                    }
                    for (size, files, _, path, modified_ms, is_dir) in stat_jobs(&jobs) {
                        total_size += size;
                        total_files += files;
                        entries.push(JunkEntry {
                            path: path.to_string_lossy().to_string(),
                            size,
                            modified_ms,
                            is_dir,
                            children: 0,
                        });
                    }
                }
            }
        }
    }

    // 回收站：专用查询逻辑
    if rule.special && rule.id == "recycle_bin" {
        let (size, count) = recycle_bin_query();
        total_size += size;
        total_files += count;
        if size > 0 {
            entries.push(JunkEntry {
                path: "$RecycleBin".to_string(),
                size,
                modified_ms: now_ms(),
                is_dir: true,
                children: 0,
            });
        }
    }

    entries.sort_by(|a, b| b.size.cmp(&a.size));
    let hidden = entries.len().saturating_sub(MAX_SHOWN_ENTRIES) as u32;
    entries.truncate(MAX_SHOWN_ENTRIES);

    CategoryStat {
        id: rule.id.to_string(),
        name: rule.name.to_string(),
        risk: rule.risk.to_string(),
        size: total_size,
        file_count: total_files,
        shown_entries: entries,
        hidden_count: hidden,
    }
}

/// 查询回收站占用（Windows：SHQueryRecycleBinW 逐盘查询）
#[cfg(windows)]
fn recycle_bin_query() -> (u64, u64) {
    #[repr(C)]
    #[allow(non_snake_case)]
    struct SHQUERYRBINFO {
        cbSize: u32,
        i64Size: i64,
        i64NumItems: i64,
    }
    unsafe extern "system" {
        fn SHQueryRecycleBinW(rootPath: *const u16, info: *mut SHQUERYRBINFO) -> i32;
    }
    let mut total_size: u64 = 0;
    let mut total_items: u64 = 0;
    for drive in crate::env::list_drives() {
        if drive.kind != "local" || drive.mount.len() < 3 {
            continue;
        }
        let mut info = SHQUERYRBINFO {
            cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32,
            i64Size: 0,
            i64NumItems: 0,
        };
        let root = crate::env::to_wide(&drive.mount);
        let ok = unsafe { SHQueryRecycleBinW(root.as_ptr(), &mut info) };
        if ok == 1 && info.i64Size > 0 {
            total_size += info.i64Size as u64;
            total_items += info.i64NumItems.max(0) as u64;
        }
    }
    (total_size, total_items)
}

/// 查询回收站/废纸篓占用（Unix：遍历用户回收站目录递归统计）
#[cfg(unix)]
fn recycle_bin_query() -> (u64, u64) {
    let Some(dir) = crate::env::trash_files_dir() else {
        return (0, 0);
    };
    let rd = match fs::read_dir(&dir) {
        Ok(rd) => rd,
        Err(_) => return (0, 0),
    };
    let jobs: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    let stats: Vec<_> = jobs.par_iter().map(|p| dir_stat(p)).collect();
    let (total_size, total_items): (u64, u64) = stats.into_iter().fold((0, 0), |(s, c), (size, files, _)| {
        (s + size, c + files.max(1))
    });
    (total_size, total_items)
}

/// 执行垃圾扫描（带进度事件）
pub fn scan(app: &AppHandle, category_ids: &[String]) -> JunkScanResult {
    let started = now_ms();
    let rules: Vec<Rule> = all_rules()
        .into_iter()
        .filter(|r| category_ids.iter().any(|id| id == r.id))
        .collect();
    let total = rules.len() as u64;

    let stats: Vec<CategoryStat> = rules
        .par_iter()
        .enumerate()
        .map(|(i, rule)| {
            let _ = app.emit(
                "magicclean://progress",
                ProgressEvent {
                    phase: "scan".into(),
                    current: i as u64,
                    total,
                    message: format!("正在扫描：{}", rule.name),
                },
            );
            scan_rule(rule)
        })
        .collect();

    let total_size: u64 = stats.iter().map(|s| s.size).sum();
    let total_files: u64 = stats.iter().map(|s| s.file_count).sum();
    let finished = now_ms();
    let _ = app.emit(
        "magicclean://progress",
        ProgressEvent {
            phase: "scan".into(),
            current: total,
            total,
            message: "扫描完成".into(),
        },
    );

    JunkScanResult {
        scan_id: format!("scan-{}", finished),
        started_ms: started,
        finished_ms: finished,
        duration_ms: (finished - started).max(0) as u64,
        total_size,
        total_files,
        categories: stats,
    }
}