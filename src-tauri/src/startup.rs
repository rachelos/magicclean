//! 启动项管理：注册表 Run 键 + 启动文件夹
use crate::models::StartupItem;
use std::path::{Path, PathBuf};
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE, KEY_WOW64_32KEY, KEY_WOW64_64KEY};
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
        .or_else(|_| RegKey::predef(spec.hive).open_subkey_with_flags(spec.subkey, access | fallback))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_startup_id_roundtrip() {
        let id = "reg:HKCU\\Run:MyApp:32";
        let rest = id.strip_prefix("reg:").unwrap();
        let parts: Vec<&str> = rest.splitn(3, ':').collect();
        assert_eq!(parts[0], "HKCU\\Run");
        assert_eq!(parts[1], "MyApp");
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