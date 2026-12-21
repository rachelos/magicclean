// 与 Rust src-tauri/src/models.rs 一一对应的 IPC 数据契约

export interface DriveInfo {
  name: string;
  mount: string;
  total: number;
  free: number;
  used: number;
  kind: string;
  is_system: boolean;
}

export interface JunkCategory {
  id: string;
  name: string;
  description: string;
  risk: string;
  default_enabled: boolean;
}

export interface JunkEntry {
  path: string;
  size: number;
  modified_ms: number;
  is_dir: boolean;
  children: number;
}

export interface CategoryStat {
  id: string;
  name: string;
  risk: string;
  size: number;
  file_count: number;
  shown_entries: JunkEntry[];
  hidden_count: number;
}

export interface JunkScanResult {
  scan_id: string;
  started_ms: number;
  finished_ms: number;
  duration_ms: number;
  total_size: number;
  total_files: number;
  categories: CategoryStat[];
}

export interface CleanTarget {
  path: string;
  category_id: string;
  size: number;
}

export interface CleanOptions {
  to_recycle_bin: boolean;
}

export interface CategoryCleanStat {
  category_id: string;
  name: string;
  size: number;
  count: number;
  failed: number;
}

export interface DriveSnapshot {
  mount: string;
  free: number;
  total: number;
}

export interface CleanReport {
  record_id: string;
  timestamp_ms: number;
  duration_ms: number;
  freed_bytes: number;
  deleted_count: number;
  failed_count: number;
  to_recycle_bin: boolean;
  categories: CategoryCleanStat[];
  drives: DriveSnapshot[];
  note: string;
}

export interface CategoryDelta {
  category_id: string;
  name: string;
  a_size: number;
  b_size: number;
  delta: number;
}

export interface DriveDelta {
  mount: string;
  a_free: number;
  b_free: number;
  delta: number;
}

export interface HistoryDiff {
  a: CleanReport;
  b: CleanReport;
  freed_delta: number;
  category_deltas: CategoryDelta[];
  drive_deltas: DriveDelta[];
}

export interface LargeFile {
  path: string;
  size: number;
  modified_ms: number;
  extension: string;
}

export interface DupFile {
  path: string;
  size: number;
  modified_ms: number;
}

export interface DuplicateGroup {
  hash: string;
  size: number;
  files: DupFile[];
  wasted: number;
}

export interface UsageNode {
  name: string;
  path: string;
  size: number;
  is_dir: boolean;
  children: UsageNode[];
}

export interface StartupItem {
  id: string;
  name: string;
  command: string;
  source: string;
  location: string;
  enabled: boolean;
}

export interface ProgressEvent {
  phase: string;
  current: number;
  total: number;
  message: string;
}