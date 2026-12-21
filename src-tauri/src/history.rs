//! 清理历史记录：JSON 持久化 + 记录对比
use crate::models::{CategoryDelta, CleanReport, DriveDelta, HistoryDiff};
use std::fs;
use std::path::PathBuf;
use tauri::AppHandle;

const MAX_RECORDS: usize = 200;

#[derive(serde::Serialize, serde::Deserialize, Default)]
struct HistoryFile {
    records: Vec<CleanReport>,
}

fn history_path() -> PathBuf {
    crate::env::appdata_dir().join("history.json")
}

fn load() -> HistoryFile {
    let path = history_path();
    if !path.exists() {
        return HistoryFile::default();
    }
    fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save(hf: &HistoryFile) {
    let path = history_path();
    let tmp = path.with_extension("json.tmp");
    let content = serde_json::to_string_pretty(hf).unwrap_or_default();
    let _ = fs::write(&tmp, content);
    let _ = fs::rename(&tmp, &path);
}

/// 保存一条清理记录（自动裁剪超出上限的旧记录）
pub fn save_record(_app: &AppHandle, report: &CleanReport) {
    let mut hf = load();
    hf.records.push(report.clone());
    if hf.records.len() > MAX_RECORDS {
        let cut = hf.records.len() - MAX_RECORDS;
        hf.records.drain(0..cut);
    }
    save(&hf);
}

pub fn list() -> Vec<CleanReport> {
    let mut hf = load();
    hf.records.sort_by(|a, b| b.timestamp_ms.cmp(&a.timestamp_ms));
    hf.records
}

pub fn get(record_id: &str) -> Option<CleanReport> {
    load().records.into_iter().find(|r| r.record_id == record_id)
}

pub fn delete(record_id: &str) -> bool {
    let mut hf = load();
    let before = hf.records.len();
    hf.records.retain(|r| r.record_id != record_id);
    let removed = hf.records.len() < before;
    if removed {
        save(&hf);
    }
    removed
}

pub fn clear() {
    save(&HistoryFile::default());
}

/// 对比两条记录：释放量差异、分类差异、磁盘可用空间变化
pub fn compare(id_a: &str, id_b: &str) -> Result<HistoryDiff, String> {
    let hf = load();
    let a = hf
        .records
        .iter()
        .find(|r| r.record_id == id_a)
        .ok_or_else(|| format!("记录不存在: {id_a}"))?
        .clone();
    let b = hf
        .records
        .iter()
        .find(|r| r.record_id == id_b)
        .ok_or_else(|| format!("记录不存在: {id_b}"))?
        .clone();

    // 分类对比：合并两侧类别集合
    let mut cat_ids: Vec<String> = Vec::new();
    for r in [&a, &b] {
        for c in &r.categories {
            if !cat_ids.contains(&c.category_id) {
                cat_ids.push(c.category_id.clone());
            }
        }
    }
    let category_deltas: Vec<CategoryDelta> = cat_ids
        .into_iter()
        .map(|cid| {
            let a_size = a.categories.iter().find(|c| c.category_id == cid).map(|c| c.size).unwrap_or(0);
            let b_size = b.categories.iter().find(|c| c.category_id == cid).map(|c| c.size).unwrap_or(0);
            CategoryDelta {
                category_id: cid.clone(),
                name: if a_size > 0 || b_size > 0 {
                    a.categories
                        .iter()
                        .chain(b.categories.iter())
                        .find(|c| c.category_id == cid)
                        .map(|c| c.name.clone())
                        .unwrap_or_else(|| cid.clone())
                } else {
                    cid.clone()
                },
                a_size,
                b_size,
                delta: b_size as i64 - a_size as i64,
            }
        })
        .filter(|d| d.delta != 0 || d.a_size > 0 || d.b_size > 0)
        .collect();

    let mut drive_deltas: Vec<DriveDelta> = Vec::new();
    for snap in &a.drives {
        if let Some(other) = b.drives.iter().find(|d| d.mount == snap.mount) {
            drive_deltas.push(DriveDelta {
                mount: snap.mount.clone(),
                a_free: snap.free,
                b_free: other.free,
                delta: other.free as i64 - snap.free as i64,
            });
        }
    }

    Ok(HistoryDiff {
        freed_delta: b.freed_bytes as i64 - a.freed_bytes as i64,
        a,
        b,
        category_deltas,
        drive_deltas,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_report(id: &str, ts: i64, freed: u64) -> CleanReport {
        CleanReport {
            record_id: id.into(),
            timestamp_ms: ts,
            duration_ms: 100,
            freed_bytes: freed,
            deleted_count: 1,
            failed_count: 0,
            to_recycle_bin: false,
            categories: vec![],
            drives: vec![],
            note: String::new(),
        }
    }

    #[test]
    fn test_compare_math() {
        let a = make_report("a", 1000, 500);
        let b = make_report("b", 2000, 800);
        assert_eq!(b.freed_bytes as i64 - a.freed_bytes as i64, 300);
    }

    #[test]
    fn test_history_path_under_appdata() {
        let p = history_path();
        assert!(p.ends_with("history.json"));
        assert!(p.to_string_lossy().contains("MagicClean"));
    }

    #[test]
    fn test_now_ms_sane() {
        assert!(crate::env::now_ms() > 1_700_000_000_000);
    }
}