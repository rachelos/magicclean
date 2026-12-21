//! Windows 系统环境工具：路径展开、磁盘枚举、时间辅助
use crate::models::DriveInfo;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use winapi::um::fileapi::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives};

/// 当前 Unix 时间戳（毫秒）
pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// 展开 %VAR% 环境变量（如 %TEMP%、%LocalAppData%）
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
                if let Ok(v) = std::env::var(&name) {
                    out.push_str(&v);
                } else {
                    out.push('%');
                    out.push_str(&name);
                    out.push('%');
                }
            } else {
                out.push('%');
                out.push_str(&name);
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// 简单 glob 匹配（仅支持 * 与 ?）
pub fn glob_match(pattern: &str, text: &str) -> bool {
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let p_lower: Vec<char> = pattern.chars().flat_map(|c| c.to_lowercase()).collect();
    gm(&p_lower, &t)
}

/// 回溯式 glob 匹配（支持 * 与 ?）
fn gm(p: &[char], t: &[char]) -> bool {
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star: Option<usize> = None;
    let mut t_back = 0usize;
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            pi += 1;
            t_back = ti;
        } else if let Some(s) = star {
            pi = s + 1;
            t_back += 1;
            ti = t_back;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// 把含 `*` 通配段的路径模板展开为具体目录列表
/// 例：`%LocalAppData%\Google\Chrome\User Data\*\Cache` → 每个 Profile 目录下的 Cache
pub fn expand_glob_dirs(template: &str) -> Vec<PathBuf> {
    let expanded = expand_env(template);
    let segments: Vec<&str> = expanded
        .split(['\\', '/'])
        .filter(|s| !s.is_empty())
        .collect();
    if segments.is_empty() {
        return Vec::new();
    }

    // 第一段可能是盘符（C:）
    let mut current: Vec<PathBuf> = Vec::new();
    let mut start = PathBuf::new();
    if segments[0].ends_with(':') {
        start.push(format!("{}\\", segments[0]));
        // 继续处理后续段
        let mut level: Vec<PathBuf> = vec![start];
        for (i, seg) in segments.iter().enumerate().skip(1) {
            if *seg == "*" {
                let mut next = Vec::new();
                for base in &level {
                    if let Ok(rd) = std::fs::read_dir(base) {
                        for e in rd.flatten() {
                            let ft = e.file_type().ok();
                            if ft.map(|f| f.is_dir()).unwrap_or(false) {
                                next.push(e.path());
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
            let _ = i;
        }
        current = level;
    } else {
        current.push(PathBuf::from(segments[0]));
        for seg in segments.iter().skip(1) {
            if *seg == "*" {
                let mut next = Vec::new();
                for base in &current {
                    if let Ok(rd) = std::fs::read_dir(base) {
                        for e in rd.flatten() {
                            let ft = e.file_type().ok();
                            if ft.map(|f| f.is_dir()).unwrap_or(false) {
                                next.push(e.path());
                            }
                        }
                    }
                    if next.len() > 64 {
                        break;
                    }
                }
                current = next;
            } else {
                current = current.iter().map(|b| b.join(seg)).collect();
            }
        }
    }

    current.into_iter().filter(|p| p.exists()).collect()
}

/// 枚举本机磁盘分区
pub fn list_drives() -> Vec<DriveInfo> {
    let mut out = Vec::new();
    let mask = unsafe { GetLogicalDrives() };
    if mask == 0 {
        return out;
    }
    for i in 0..26u32 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let letter = (b'A' + i as u8) as char;
        let root = format!("{}:\\", letter);
        let root_wide = to_wide(&root);
        let dtype = unsafe { GetDriveTypeW(root_wide.as_ptr()) };
        let kind = match dtype {
            2 => "removable",
            3 => "local",
            4 => "network",
            5 => "cdrom",
            _ => continue, // 未就绪/软驱等跳过
        };
        let (total, free) = disk_space(&root).unwrap_or((0, 0));
        if total == 0 {
            continue;
        }
        out.push(DriveInfo {
            name: format!("{} 盘", letter),
            mount: root.clone(),
            total,
            free,
            used: total.saturating_sub(free),
            kind: kind.to_string(),
            is_system: letter == 'C',
        });
    }
    out
}

/// 查询路径所在卷的 (total, free) 字节数
pub fn disk_space(path: &str) -> Option<(u64, u64)> {
    #[repr(C)]
    #[derive(Default)]
    struct ULargeInteger {
        low: u32,
        high: u32,
    }
    let mut free_avail = ULargeInteger::default();
    let mut total = ULargeInteger::default();
    let mut total_free = ULargeInteger::default();
    let path_wide = to_wide(path);
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            path_wide.as_ptr(),
            &mut free_avail as *mut ULargeInteger as *mut _,
            &mut total as *mut ULargeInteger as *mut _,
            &mut total_free as *mut ULargeInteger as *mut _,
        )
    };
    if ok != 0 {
        let to_u64 = |v: &ULargeInteger| ((v.high as u64) << 32) | v.low as u64;
        Some((to_u64(&total), to_u64(&free_avail)))
    } else {
        None
    }
}

/// 当前用户数据目录 %APPDATA%
pub fn appdata_dir() -> PathBuf {
    let base = std::env::var("APPDATA").unwrap_or_else(|_| ".".to_string());
    let dir = Path::new(&base).join("MagicClean");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_expand_env_basic() {
        unsafe { std::env::set_var("MC_TEST_VAR", "hello") };
        assert_eq!(expand_env("a%MC_TEST_VAR%b"), "ahellob");
        assert_eq!(expand_env("%MC_NOT_EXIST_XYZ%"), "%MC_NOT_EXIST_XYZ%");
    }

    #[test]
    fn test_glob_match() {
        assert!(glob_match("thumbcache_*.db", "ThumbCache_123.DB"));
        assert!(!glob_match("*.db", "cache.ini"));
        assert!(glob_match("?.log", "a.log"));
        assert!(!glob_match("?.log", "ab.log"));
        assert!(glob_match("*", "anything"));
        assert!(glob_match("a*", "a"));
        assert!(glob_match("*ab", "dab"));
        assert!(!glob_match("a?*b", "ab"));
        assert!(glob_match("MEMORY.DMP", "memory.dmp"));
    }

    #[test]
    fn test_expand_glob_dirs_no_wildcard() {
        let dirs = expand_glob_dirs("%SystemRoot%");
        assert!(!dirs.is_empty());
        assert!(dirs[0].exists());
    }
}