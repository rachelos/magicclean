//! 跨平台环境工具：驱动器枚举、磁盘空间、环境变量展开、glob 目录展开
use crate::models::DriveInfo;
use std::path::PathBuf;
#[cfg(unix)]
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(windows)]
use winapi::um::fileapi::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives};
#[cfg(windows)]
use winapi::um::winbase::{
    DRIVE_CDROM, DRIVE_FIXED, DRIVE_NO_ROOT_DIR, DRIVE_REMOTE, DRIVE_REMOVABLE,
};
#[cfg(windows)]
use winapi::um::winnt::ULARGE_INTEGER;

/// 当前 Unix 时间戳（毫秒）
pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// 转为 UTF-16 宽字符串（Windows API 参数用）
#[cfg(windows)]
pub fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

// ---------------------------------------------------------------------------
// 驱动器与磁盘空间
// ---------------------------------------------------------------------------

/// 枚举所有逻辑驱动器（Windows：盘符；Unix：真实挂载点）
pub fn list_drives() -> Vec<DriveInfo> {
    platform_list_drives()
}

#[cfg(windows)]
fn platform_list_drives() -> Vec<DriveInfo> {
    let mut drives = Vec::new();
    let mask = unsafe { GetLogicalDrives() };
    if mask == 0 {
        return drives;
    }
    for i in 0..26u32 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let letter = (b'A' + i as u8) as char;
        let root = format!("{}:\\", letter);
        let wide = to_wide(&root);
        let dtype = unsafe { GetDriveTypeW(wide.as_ptr()) };
        let kind = match dtype {
            DRIVE_NO_ROOT_DIR => continue,
            DRIVE_REMOVABLE => "removable",
            DRIVE_FIXED => "local",
            DRIVE_REMOTE => "network",
            DRIVE_CDROM => "cdrom",
            _ => "local",
        }
        .to_string();
        match disk_space(&root) {
            Some((total, free)) => drives.push(DriveInfo {
                name: format!("{} 盘", letter),
                mount: root,
                total,
                free,
                used: total.saturating_sub(free),
                kind,
                is_system: letter == 'C',
            }),
            None => {}
        }
    }
    drives
}

#[cfg(unix)]
fn platform_list_drives() -> Vec<DriveInfo> {
    // 伪/虚拟文件系统，不是真实存储
    const VIRTUAL_FS: &[&str] = &[
        "proc", "sysfs", "devtmpfs", "devpts", "tmpfs", "ramfs", "cgroup", "cgroup2", "pstore",
        "bpf", "autofs", "binfmt_misc", "debugfs", "securityfs", "tracefs", "fusectl", "configfs",
        "hugetlbfs", "mqueue", "overlay", "squashfs", "iso9660", "efivarfs", "rpc_pipefs", "nsfs",
        // macOS 系统卷内部挂载
        "devfs", "map", "nullfs",
    ];
    // 网络文件系统类型
    const NETWORK_FS: &[&str] = &[
        "nfs", "nfs4", "cifs", "smbfs", "smb3", "afpfs", "webdav", "webdavs", "sshfs", "9p",
    ];
    let disks = sysinfo::Disks::new_with_refreshed_list();
    let mut seen_mount = std::collections::HashSet::new();
    // 按（文件系统, 容量）去重：macOS 的 / 与 /System/Volumes/Data 同卷只留一个
    let mut seen_vol = std::collections::HashSet::new();
    let mut out = Vec::new();
    for d in disks.list() {
        let mount = d.mount_point().to_string_lossy().to_string();
        if !seen_mount.insert(mount.clone()) {
            continue;
        }
        let fs_name = d.file_system().to_string_lossy().to_lowercase();
        if VIRTUAL_FS.iter().any(|v| fs_name == *v) {
            continue;
        }
        // 跳过系统虚拟挂载点目录
        if mount.starts_with("/snap/")
            || mount.starts_with("/sys/")
            || mount.starts_with("/proc/")
            || mount.starts_with("/dev/")
            || mount.starts_with("/run/")
            || mount.starts_with("/boot/")
            || mount.starts_with("/efi")
            || mount.starts_with("/System/volumes/")
            || mount.starts_with("/Volumes/.timemachine")
        {
            continue;
        }
        let total = d.total_space();
        if total == 0 {
            continue;
        }
        if !seen_vol.insert((fs_name.clone(), total)) {
            continue;
        }
        let free = d.available_space();
        let kind = if NETWORK_FS.iter().any(|n| fs_name == *n) {
            "network"
        } else if d.is_removable() {
            "removable"
        } else {
            "local"
        };
        let device = d.name().to_string_lossy().to_string();
        let is_system = mount == "/";
        let name = if !device.is_empty() {
            device
        } else {
            mount.clone()
        };
        out.push(DriveInfo {
            name,
            mount,
            total,
            free,
            used: total.saturating_sub(free),
            kind: kind.to_string(),
            is_system,
        });
    }
    out
}

/// 指定路径的剩余与总空间（字节）
pub fn disk_space(path: &str) -> Option<(u64, u64)> {
    platform_disk_space(path)
}

#[cfg(windows)]
fn platform_disk_space(path: &str) -> Option<(u64, u64)> {
    let wide = to_wide(path);
    // GetDiskFreeSpaceExW 要求 ULARGE_INTEGER（64 位对齐结构），不能直接传 *mut u64
    let mut free = unsafe { std::mem::zeroed::<ULARGE_INTEGER>() };
    let mut total = unsafe { std::mem::zeroed::<ULARGE_INTEGER>() };
    let mut total_avail = unsafe { std::mem::zeroed::<ULARGE_INTEGER>() };
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut free,
            &mut total,
            &mut total_avail,
        )
    };
    if ok == 0 {
        None
    } else {
        // ULARGE_INTEGER 是 winapi UNION! 生成的元组结构体，QuadPart 为 unsafe 访问方法
        Some((unsafe { *total.QuadPart() }, unsafe { *free.QuadPart() }))
    }
}

#[cfg(unix)]
fn platform_disk_space(path: &str) -> Option<(u64, u64)> {
    let disks = sysinfo::Disks::new_with_refreshed_list();
    let mut cur = Path::new(path).to_path_buf();
    loop {
        for d in disks.list() {
            if cur == *d.mount_point() {
                return Some((d.total_space(), d.available_space()));
            }
        }
        if !cur.pop() {
            return None;
        }
    }
}

// ---------------------------------------------------------------------------
// 应用数据目录
// ---------------------------------------------------------------------------

/// 程序数据目录（跨平台），自动创建
pub fn appdata_dir() -> PathBuf {
    let dir = app_base_dir().join("MagicClean");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

#[cfg(windows)]
fn app_base_dir() -> PathBuf {
    std::env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
}

#[cfg(target_os = "macos")]
fn app_base_dir() -> PathBuf {
    std::env::var("HOME")
        .map(|h| Path::new(&h).join("Library/Application Support"))
        .unwrap_or_else(|_| PathBuf::from("."))
}

#[cfg(all(unix, not(target_os = "macos")))]
fn app_base_dir() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
        if !xdg.is_empty() {
            return PathBuf::from(xdg);
        }
    }
    std::env::var("HOME")
        .map(|h| Path::new(&h).join(".local/share"))
        .unwrap_or_else(|_| PathBuf::from("."))
}

// ---------------------------------------------------------------------------
// 回收站目录（Unix）
// ---------------------------------------------------------------------------

/// 回收站内容目录：macOS ~/.Trash；Linux freedesktop Trash/files
#[cfg(unix)]
pub fn trash_files_dir() -> Option<PathBuf> {
    let home = std::env::var("HOME").ok()?;
    let sub = if cfg!(target_os = "macos") {
        ".Trash"
    } else {
        ".local/share/Trash/files"
    };
    Some(Path::new(&home).join(sub))
}

/// Linux freedesktop Trash 元数据目录（macOS 无此概念）
#[cfg(all(unix, not(target_os = "macos")))]
pub fn trash_info_dir() -> Option<PathBuf> {
    let home = std::env::var("HOME").ok()?;
    Some(Path::new(&home).join(".local/share/Trash/info"))
}

// ---------------------------------------------------------------------------
// 环境变量与路径展开
// ---------------------------------------------------------------------------

/// 展开路径中的 %VAR%（Windows 风格）与 $VAR / ${VAR}（Unix 风格）
pub fn expand_env(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '%' {
            let mut name = String::new();
            let mut closed = false;
            for c2 in chars.by_ref() {
                if c2 == '%' {
                    closed = true;
                    break;
                }
                name.push(c2);
            }
            if closed {
                match std::env::var(&name) {
                    Ok(v) => out.push_str(&v),
                    Err(_) => {
                        out.push('%');
                        out.push_str(&name);
                        out.push('%');
                    }
                }
            } else {
                out.push('%');
                out.push_str(&name);
            }
        } else if c == '$' {
            expand_dollar(&mut chars, &mut out);
        } else {
            out.push(c);
        }
    }
    out
}

/// 处理 `$VAR` / `${VAR}` 形式；无法识别时原样保留 `$`
fn expand_dollar(chars: &mut std::iter::Peekable<std::str::Chars>, out: &mut String) {
    let is_brace = chars.peek() == Some(&'{');
    let starts_name = chars
        .peek()
        .map(|c2| c2.is_ascii_alphanumeric() || *c2 == '_')
        .unwrap_or(false);
    if !is_brace && !starts_name {
        out.push('$');
        return;
    }
    let mut name = String::new();
    if is_brace {
        chars.next(); // 消耗 '{'
        let mut closed = false;
        for c2 in chars.by_ref() {
            if c2 == '}' {
                closed = true;
                break;
            }
            name.push(c2);
        }
        if closed {
            push_env_var(out, &name);
        } else {
            out.push('$');
            out.push('{');
            out.push_str(&name);
        }
    } else {
        let mut delim = '\0';
        while let Some(c2) = chars.next() {
            if c2.is_ascii_alphanumeric() || c2 == '_' {
                name.push(c2);
            } else {
                delim = c2;
                break;
            }
        }
        push_env_var(out, &name);
        if delim != '\0' {
            out.push(delim);
        }
    }
}

fn push_env_var(out: &mut String, name: &str) {
    match std::env::var(name) {
        Ok(v) => out.push_str(&v),
        Err(_) => {
            out.push('$');
            out.push_str(name);
        }
    }
}

/// 展开含 `*` 通配的路径为实际目录列表；非通配路径直接返回
pub fn expand_glob_dirs(template: &str) -> Vec<PathBuf> {
    let expanded = expand_env(template);
    if expanded.is_empty() {
        return Vec::new();
    }
    // Unix 绝对路径以 / 开头；Windows 盘符段形如 "C:"
    let absolute = expanded.starts_with('/') || expanded.starts_with('\\');
    let segments: Vec<&str> = expanded
        .split(['\\', '/'])
        .filter(|s| !s.is_empty())
        .collect();
    if segments.is_empty() {
        return Vec::new();
    }
    let mut level: Vec<PathBuf> = Vec::new();
    let mut idx = 0;
    if segments[0].len() == 2 && segments[0].ends_with(':') {
        // Windows 盘符（"C:" + 分隔符 = 根 "C:\"）
        let root_sep = if cfg!(windows) { "\\" } else { "/" };
        level.push(PathBuf::from(format!("{}{}", segments[0], root_sep)));
        idx = 1;
    } else if absolute {
        level.push(PathBuf::from("/"));
    } else {
        level.push(PathBuf::from(segments[0]));
        idx = 1;
    }
    for seg in segments.iter().skip(idx) {
        if *seg == "*" {
            let mut next: Vec<PathBuf> = Vec::new();
            for base in &level {
                if let Ok(rd) = std::fs::read_dir(base) {
                    for entry in rd.flatten() {
                        if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                            next.push(entry.path());
                        }
                    }
                }
                if next.len() > 64 {
                    break;
                }
            }
            level = next;
        } else {
            level = level.iter().map(|b| b.join(seg)).collect();
        }
    }
    level.into_iter().filter(|p| p.exists()).collect()
}

/// 文件名通配（支持 * 与 ?），迭代回溯实现（区分大小写，调用方负责小写化）
pub fn glob_match(pattern: &str, name: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let n: Vec<char> = name.chars().collect();
    let (mut pi, mut ni) = (0usize, 0usize);
    // 记录最近的 '*' 位置，失配时回退让 '*' 多吞一个字符
    let mut star: Option<usize> = None;
    let mut star_ni = 0usize;
    while ni < n.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == n[ni]) {
            pi += 1;
            ni += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            star_ni = ni;
            pi += 1;
        } else if let Some(s) = star {
            star_ni += 1;
            ni = star_ni;
            pi = s + 1;
        } else {
            return false;
        }
    }
    // 模式末尾剩余的 '*' 可匹配空串
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// 人类可读的文件大小
pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = bytes as f64;
    let mut i = 0;
    while v >= 1024.0 && i < UNITS.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{} {}", bytes, UNITS[i])
    } else {
        format!("{:.2} {}", v, UNITS[i])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_expand_env_variable() {
        unsafe { std::env::set_var("MC_TEST_VAR", "hello") };
        assert_eq!(expand_env("%MC_TEST_VAR%"), "hello");
        unsafe { std::env::remove_var("MC_TEST_VAR") };
    }

    #[test]
    fn test_expand_env_dollar() {
        unsafe { std::env::set_var("MC_TEST_VAR", "hello") };
        assert_eq!(expand_env("$MC_TEST_VAR/x"), "hello/x");
        assert_eq!(expand_env("${MC_TEST_VAR}-y"), "hello-y");
        assert_eq!(expand_env("$MC_NO_SUCH_VAR_XYZ/q"), "$MC_NO_SUCH_VAR_XYZ/q");
        assert_eq!(expand_env("a$ bc"), "a$ bc");
        assert_eq!(expand_env("$"), "$");
        assert_eq!(expand_env("${MC_TEST_VAR"), "${MC_TEST_VAR");
        unsafe { std::env::remove_var("MC_TEST_VAR") };
    }

    #[test]
    fn test_expand_env_unknown_kept() {
        assert_eq!(expand_env("%MC_NO_SUCH_VAR%"), "%MC_NO_SUCH_VAR%");
    }

    #[test]
    fn test_glob_match() {
        // 与 junk.rs 规则中实际使用的模式一致
        assert!(glob_match("*.tmp", "a.tmp"));
        assert!(glob_match("thumbcache_*.db", "thumbcache_1_2.db"));
        assert!(!glob_match("thumbcache_*.db", "iconcache_1.db"));
        assert!(!glob_match("*.log", "a.logx"));
        assert!(glob_match("?.tmp", "b.tmp"));
        assert!(!glob_match("?.tmp", "bb.tmp"));
        assert!(glob_match("*", "anything"));
        assert!(glob_match("*", ""));
        assert!(glob_match("*.*", "x~1abc.dat"));
        assert!(!glob_match("MEMORY.DMP", "MEMORY"));
    }

    #[test]
    fn test_expand_glob_dirs_no_wildcard() {
        // 临时目录在所有平台都存在
        let tmp = std::env::temp_dir().to_string_lossy().to_string();
        let dirs = expand_glob_dirs(&tmp);
        assert_eq!(dirs.len(), 1);
        assert!(dirs[0].exists());
    }
}