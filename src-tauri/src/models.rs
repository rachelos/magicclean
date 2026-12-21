//! MagicClean 共享数据模型（Rust <-> TypeScript IPC 契约）
use serde::{Deserialize, Serialize};

/// 磁盘分区概览
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct DriveInfo {
    pub name: String,
    pub mount: String,
    pub total: u64,
    pub free: u64,
    pub used: u64,
    pub kind: String,
    pub is_system: bool,
}

/// 垃圾清理类别（静态规则元数据）
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct JunkCategory {
    pub id: String,
    pub name: String,
    pub description: String,
    /// safe / low —— 清理风险等级
    pub risk: String,
    pub default_enabled: bool,
}

/// 单条垃圾条目
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct JunkEntry {
    pub path: String,
    pub size: u64,
    pub modified_ms: i64,
    pub is_dir: bool,
    pub children: u32,
}

/// 单个类别的扫描统计
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct CategoryStat {
    pub id: String,
    pub name: String,
    pub risk: String,
    pub size: u64,
    pub file_count: u64,
    /// 按大小排序后展示的前 N 条（UI 用）
    pub shown_entries: Vec<JunkEntry>,
    /// 未展示的条目数（超出展示上限）
    pub hidden_count: u32,
}

/// 垃圾扫描结果
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct JunkScanResult {
    pub scan_id: String,
    pub started_ms: i64,
    pub finished_ms: i64,
    pub duration_ms: u64,
    pub total_size: u64,
    pub total_files: u64,
    pub categories: Vec<CategoryStat>,
}

/// 待清理目标（前端勾选后回传）
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct CleanTarget {
    pub path: String,
    pub category_id: String,
    pub size: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct CleanOptions {
    /// true = 移入回收站（可恢复）；false = 直接删除
    pub to_recycle_bin: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct CategoryCleanStat {
    pub category_id: String,
    pub name: String,
    pub size: u64,
    pub count: u32,
    pub failed: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct DriveSnapshot {
    pub mount: String,
    pub free: u64,
    pub total: u64,
}

/// 清理报告（同时作为历史记录条目）
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct CleanReport {
    pub record_id: String,
    pub timestamp_ms: i64,
    pub duration_ms: u64,
    pub freed_bytes: u64,
    pub deleted_count: u32,
    pub failed_count: u32,
    pub to_recycle_bin: bool,
    pub categories: Vec<CategoryCleanStat>,
    /// 清理完成后的磁盘快照，用于历史对比
    pub drives: Vec<DriveSnapshot>,
    pub note: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct CategoryDelta {
    pub category_id: String,
    pub name: String,
    pub a_size: u64,
    pub b_size: u64,
    pub delta: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct DriveDelta {
    pub mount: String,
    pub a_free: u64,
    pub b_free: u64,
    pub delta: i64,
}

/// 两条清理记录的对比结果
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct HistoryDiff {
    pub a: CleanReport,
    pub b: CleanReport,
    pub freed_delta: i64,
    pub category_deltas: Vec<CategoryDelta>,
    pub drive_deltas: Vec<DriveDelta>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct LargeFile {
    pub path: String,
    pub size: u64,
    pub modified_ms: i64,
    pub extension: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct DupFile {
    pub path: String,
    pub size: u64,
    pub modified_ms: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct DuplicateGroup {
    pub hash: String,
    pub size: u64,
    pub files: Vec<DupFile>,
    /// 可释放空间 = size * (count - 1)
    pub wasted: u64,
}

/// 磁盘占用树节点
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct UsageNode {
    pub name: String,
    pub path: String,
    pub size: u64,
    pub is_dir: bool,
    pub children: Vec<UsageNode>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct StartupItem {
    pub id: String,
    pub name: String,
    pub command: String,
    /// registry / folder
    pub source: String,
    pub location: String,
    pub enabled: bool,
}

/// 扫描/清理进度事件负载
#[derive(Serialize, Clone, Debug)]
pub struct ProgressEvent {
    /// scan / clean
    pub phase: String,
    pub current: u64,
    pub total: u64,
    pub message: String,
}