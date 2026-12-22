//! 启动项管理（跨平台）
//! - Windows：注册表 Run 键（HKCU/HKLM，含 StartupApproved 禁用状态）+ 启动文件夹
//! - macOS：~/Library/LaunchAgents 与 /Library/LaunchAgents、/Library/LaunchDaemons 的 plist
//! - Linux：~/.config/autostart 与 /etc/xdg/autostart 的 .desktop 自启动配置
use crate::models::StartupItem;

// ===========================================================================
// Windows：注册表 Run 键 + 启动文件夹
// ===========================================================================

#[cfg(windows)]
mod windows_impl {
    use super::*;
    use std::path::{Path, PathBuf};
    use winreg::enums::{
        HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY,
        KEY_WRITE,
    };
    use winreg::RegKey;

    struct RunKeySpec {
        label: &'static str,
        hive: winreg::HKEY,
        subkey: &'static str,
        /// true = 优先读 64 位视图
        wow64: bool,
    }

    fn run_key_specs() -> Vec<RunKeySpec> {
        vec![
            RunKeySpec {
                label: "HKCU\\Run",
                hive: HKEY_CURRENT_USER,
                subkey: r"Software\Microsoft\Windows\CurrentVersion\Run",
                wow64: false,
            },
            RunKeySpec {
                label: "HKLM\\Run",
                hive: HKEY_LOCAL_MACHINE,
                subkey: r"Software\Microsoft\Windows\CurrentVersion\Run",
                wow64: true,
            },
        ]
    }

    fn open_run_key(spec: &RunKeySpec) -> Option<RegKey> {
        let access = KEY_READ | KEY_WRITE;
        let primary = if spec.wow64 { KEY_WOW64_64KEY } else { KEY_WOW64_32KEY };
        let fallback = if spec.wow64 { KEY_WOW64_32KEY } else { KEY_WOW64_64KEY };
        RegKey::predef(spec.hive)
            .open_subkey_with_flags(spec.subkey, access | primary)
            .or_else(|_| {
                RegKey::predef(spec.hive).open_subkey_with_flags(spec.subkey, access | fallback)
            })
            .ok()
    }

    /// 读取 StartupApproved 状态：首字节 0x06 = 已在任务管理器中禁用
    fn is_startup_approved_enabled(hive: winreg::HKEY, value_name: &str) -> bool {
        let path = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
        let Ok(key) = RegKey::predef(hive).open_subkey_with_flags(path, KEY_READ) else {
            return true; // 无审批记录默认启用
        };
        match key.get_raw_value(value_name) {
            Ok(v) => !v.bytes.is_empty() && v.bytes[0] != 0x06,
            Err(_) => true,
        }
    }

    pub fn list() -> Vec<StartupItem> {
        let mut items = Vec::new();

        for spec in run_key_specs() {
            let Some(key) = open_run_key(&spec) else {
                continue;
            };
            for res in key.enum_values() {
                let Ok((name, value)) = res else {
                    continue;
                };
                let command = value.to_string();
                if command.trim().is_empty() {
                    continue;
                }
                let enabled = is_startup_approved_enabled(spec.hive, &name);
                let view = if spec.wow64 { "64" } else { "32" };
                items.push(StartupItem {
                    id: format!("reg:{}:{}:{}", spec.label, name, view),
                    name,
                    command,
                    source: "registry".into(),
                    location: spec.label.into(),
                    enabled,
                });
            }
        }

        // 启动文件夹（当前用户 + 所有用户）
        for folder in startup_folders() {
            if let Ok(rd) = std::fs::read_dir(&folder) {
                for entry in rd.flatten() {
                    let path = entry.path();
                    let ext = path
                        .extension()
                        .map(|e| e.to_string_lossy().to_lowercase())
                        .unwrap_or_default();
                    if ext != "lnk" && ext != "exe" {
                        continue;
                    }
                    let name = path
                        .file_stem()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default();
                    items.push(StartupItem {
                        id: format!("folder:{}", path.to_string_lossy()),
                        name,
                        command: path.to_string_lossy().to_string(),
                        source: "folder".into(),
                        location: folder.to_string_lossy().to_string(),
                        enabled: true,
                    });
                }
            }
        }

        items
    }

    fn startup_folders() -> Vec<PathBuf> {
        let mut out = Vec::new();
        if let Ok(appdata) = std::env::var("APPDATA") {
            out.push(Path::new(&appdata).join(r"Microsoft\Windows\Start Menu\Programs\Startup"));
        }
        if let Ok(programdata) = std::env::var("ProgramData") {
            out.push(Path::new(&programdata).join(r"Microsoft\Windows\Start Menu\Programs\Startup"));
        }
        out
    }

    /// 删除启动项：注册表值或启动文件夹中的文件
    pub fn remove(id: &str) -> Result<(), String> {
        if let Some(rest) = id.strip_prefix("reg:") {
            let parts: Vec<&str> = rest.splitn(3, ':').collect();
            if parts.len() < 2 {
                return Err("非法的启动项 ID".into());
            }
            let (label, value_name) = (parts[0], parts[1]);
            let spec = run_key_specs()
                .into_iter()
                .find(|s| s.label == label)
                .ok_or_else(|| format!("未找到注册表位置: {label}"))?;
            let key = open_run_key(&spec).ok_or_else(|| format!("无法打开注册表键: {label}"))?;
            key.delete_value(value_name)
                .map_err(|e| format!("删除失败: {e}"))?;
            Ok(())
        } else if let Some(path) = id.strip_prefix("folder:") {
            let p = Path::new(path);
            if !p.exists() {
                return Err("文件不存在（可能已被删除）".into());
            }
            std::fs::remove_file(p).map_err(|e| format!("删除失败: {e}"))?;
            Ok(())
        } else {
            Err("未知的启动项类型".into())
        }
    }
}

// ===========================================================================
// macOS：launchd LaunchAgents / LaunchDaemons（plist 文本解析）
// ===========================================================================

#[cfg(target_os = "macos")]
mod macos_impl {
    use super::*;
    use std::path::{Path, PathBuf};

    /// 用户级在前、系统级在后（系统级删除通常需要管理员权限）
    fn launch_dirs() -> Vec<(String, PathBuf)> {
        let mut out = Vec::new();
        if let Ok(home) = std::env::var("HOME") {
            out.push(("user".into(), Path::new(&home).join("Library/LaunchAgents")));
        }
        out.push(("local".into(), PathBuf::from("/Library/LaunchAgents")));
        out.push(("system".into(), PathBuf::from("/Library/LaunchDaemons")));
        out
    }

    pub fn list() -> Vec<StartupItem> {
        let mut items = Vec::new();
        for (scope, dir) in launch_dirs() {
            let Ok(rd) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in rd.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("plist") {
                    continue;
                }
                let name = path
                    .file_stem()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                let command = std::fs::read_to_string(&path)
                    .ok()
                    .and_then(|s| extract_plist_program(&s))
                    .unwrap_or_else(|| path.to_string_lossy().to_string());
                items.push(StartupItem {
                    id: format!("launchagent:{}:{}", scope, path.to_string_lossy()),
                    name,
                    command,
                    source: "launchagent".into(),
                    location: dir.to_string_lossy().to_string(),
                    enabled: true,
                });
            }
        }
        items
    }

    /// 从 plist 文本提取要执行的程序：优先 ProgramArguments 首项，其次 Program 键
    pub fn extract_plist_program(content: &str) -> Option<String> {
        for key in ["ProgramArguments", "Program"] {
            let marker = format!("<key>{key}</key>");
            if let Some(pos) = content.find(&marker) {
                if let Some(s) = first_string_after(&content[pos + marker.len()..]) {
                    let s = s.trim();
                    if !s.is_empty() {
                        return Some(s.to_string());
                    }
                }
            }
        }
        None
    }

    /// 取文本中第一个 <string>...</string> 的内容（非贪婪）
    fn first_string_after(s: &str) -> Option<String> {
        let start = s.find("<string>")? + "<string>".len();
        let end = s[start..].find("</string>")? + start;
        if end < start {
            return None;
        }
        Some(s[start..end].to_string())
    }

    pub fn remove(id: &str) -> Result<(), String> {
        // id 格式：launchagent:<scope>:<path>（path 本身可能含 ':'，取最后两段之外的全部）
        let rest = id
            .strip_prefix("launchagent:")
            .ok_or_else(|| "未知的启动项类型".to_string())?;
        let (_, path) = rest
            .split_once(':')
            .ok_or_else(|| "非法的启动项 ID".to_string())?;
        let p = Path::new(path);
        if !p.exists() {
            return Err("文件不存在（可能已被移除）".into());
        }
        std::fs::remove_file(p).map_err(|e| format!("删除失败: {e}（系统级项目可能需要管理员权限）"))?;
        Ok(())
    }
}

// ===========================================================================
// Linux：XDG autostart（.desktop 文件）
// ===========================================================================

#[cfg(all(unix, not(target_os = "macos")))]
mod linux_impl {
    use super::*;
    use std::path::{Path, PathBuf};

    /// 用户级在前、系统级在后（系统级删除通常需要管理员权限）
    fn autostart_dirs() -> Vec<(String, PathBuf)> {
        let mut out = Vec::new();
        if let Ok(home) = std::env::var("HOME") {
            out.push(("user".into(), Path::new(&home).join(".config/autostart")));
        }
        out.push(("system".into(), PathBuf::from("/etc/xdg/autostart")));
        out
    }

    pub fn list() -> Vec<StartupItem> {
        let mut items = Vec::new();
        for (scope, dir) in autostart_dirs() {
            let Ok(rd) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in rd.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                    continue;
                }
                let Ok(content) = std::fs::read_to_string(&path) else {
                    continue;
                };
                let (name, exec, hidden) = parse_desktop_entry(&content);
                let fallback_name = path
                    .file_stem()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                items.push(StartupItem {
                    id: format!("autostart:{}:{}", scope, path.to_string_lossy()),
                    name: name.filter(|s| !s.trim().is_empty()).unwrap_or(fallback_name),
                    command: exec.unwrap_or_else(|| path.to_string_lossy().to_string()),
                    source: "autostart".into(),
                    location: dir.to_string_lossy().to_string(),
                    enabled: !hidden,
                });
            }
        }
        items
    }

    /// 解析 .desktop 文件的 Name= / Exec= / Hidden=（忽略 Name[zh_CN] 等本地化键）
    pub fn parse_desktop_entry(content: &str) -> (Option<String>, Option<String>, bool) {
        let mut name: Option<String> = None;
        let mut exec: Option<String> = None;
        let mut hidden = false;
        for line in content.lines() {
            let line = line.trim();
            if let Some(v) = line.strip_prefix("Name=") {
                if name.is_none() {
                    name = Some(v.to_string());
                }
            } else if let Some(v) = line.strip_prefix("Exec=") {
                if exec.is_none() {
                    exec = Some(v.to_string());
                }
            } else if let Some(v) = line.strip_prefix("Hidden=") {
                if v.trim() == "true" {
                    hidden = true;
                }
            }
        }
        (name, exec, hidden)
    }

    pub fn remove(id: &str) -> Result<(), String> {
        // id 格式：autostart:<scope>:<path>
        let rest = id
            .strip_prefix("autostart:")
            .ok_or_else(|| "未知的启动项类型".to_string())?;
        let (_, path) = rest
            .split_once(':')
            .ok_or_else(|| "非法的启动项 ID".to_string())?;
        let p = Path::new(path);
        if !p.exists() {
            return Err("文件不存在（可能已被移除）".into());
        }
        std::fs::remove_file(p).map_err(|e| format!("删除失败: {e}（系统级项目可能需要管理员权限）"))?;
        Ok(())
    }
}

// ===========================================================================
// 平台分发
// ===========================================================================

#[cfg(windows)]
pub fn list() -> Vec<StartupItem> {
    windows_impl::list()
}

#[cfg(target_os = "macos")]
pub fn list() -> Vec<StartupItem> {
    macos_impl::list()
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn list() -> Vec<StartupItem> {
    linux_impl::list()
}

#[cfg(windows)]
pub fn remove(id: &str) -> Result<(), String> {
    windows_impl::remove(id)
}

#[cfg(target_os = "macos")]
pub fn remove(id: &str) -> Result<(), String> {
    macos_impl::remove(id)
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn remove(id: &str) -> Result<(), String> {
    linux_impl::remove(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn test_startup_id_roundtrip() {
        let id = "reg:HKCU\\Run:MyApp:32";
        let rest = id.strip_prefix("reg:").unwrap();
        let parts: Vec<&str> = rest.splitn(3, ':').collect();
        assert_eq!(parts[0], "HKCU\\Run");
        assert_eq!(parts[1], "MyApp");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn test_plist_program_extraction() {
        let plist = r#"<?xml version="1.0"?>
<plist version="1.0"><dict>
<key>Label</key><string>com.example.agent</string>
<key>ProgramArguments</key><array><string>/usr/local/bin/foo</string><string>--flag</string></array>
</dict></plist>"#;
        assert_eq!(
            macos_impl::extract_plist_program(plist),
            Some("/usr/local/bin/foo".to_string())
        );
        let plist2 = "<key>Program</key><string>/Applications/Bar.app/Contents/MacOS/Bar</string>";
        assert_eq!(
            macos_impl::extract_plist_program(plist2),
            Some("/Applications/Bar.app/Contents/MacOS/Bar".to_string())
        );
        assert_eq!(macos_impl::extract_plist_program("<dict></dict>"), None);
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn test_desktop_entry_parsing() {
        let entry = "[Desktop Entry]\nType=Application\nName[zh_CN]=示例应用\nName=Demo App\nExec=/usr/bin/demo --autostart\nHidden=true\n";
        let (name, exec, hidden) = linux_impl::parse_desktop_entry(entry);
        assert_eq!(name.as_deref(), Some("Demo App"));
        assert_eq!(exec.as_deref(), Some("/usr/bin/demo --autostart"));
        assert!(hidden);
    }

    #[test]
    fn test_unknown_id_rejected() {
        assert!(remove("garbage:id").is_err());
    }

    #[test]
    fn test_list_runs_without_panic() {
        let _ = list();
    }
}