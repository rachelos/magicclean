// Tauri IPC 封装：所有 invoke 调用的统一出口
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  CleanOptions,
  CleanReport,
  CleanTarget,
  DuplicateGroup,
  DriveInfo,
  HistoryDiff,
  JunkCategory,
  JunkScanResult,
  LargeFile,
  ProgressEvent,
  StartupItem,
  UsageNode,
} from "./types";

export type { UnlistenFn };

export const api = {
  driveOverview: () => invoke<DriveInfo[]>("get_drive_overview"),
  junkCategories: () => invoke<JunkCategory[]>("get_junk_categories"),
  scanJunk: (categoryIds: string[]) =>
    invoke<JunkScanResult>("scan_junk", { categoryIds }),
  cleanJunk: (targets: CleanTarget[], options: CleanOptions) =>
    invoke<CleanReport>("clean_junk", { targets, options }),
  scanLargeFiles: (root: string, minSizeMb: number, limit: number) =>
    invoke<LargeFile[]>("scan_large_files", { root, minSizeMb, limit }),
  scanDuplicates: (roots: string[], minSizeMb: number, maxGroups: number) =>
    invoke<DuplicateGroup[]>("scan_duplicates", { roots, minSizeMb, maxGroups }),
  scanDiskUsage: (path: string, maxDepth: number, maxNodes: number) =>
    invoke<UsageNode>("scan_disk_usage", { path, maxDepth, maxNodes }),
  listStartup: () => invoke<StartupItem[]>("list_startup_items"),
  removeStartup: (id: string) => invoke<void>("remove_startup_item", { id }),
  reveal: (path: string) => invoke<void>("reveal_in_explorer", { path }),
  os: () => invoke<string>("get_os"),
  listHistory: () => invoke<CleanReport[]>("list_history"),
  compareHistory: (idA: string, idB: string) =>
    invoke<HistoryDiff>("compare_history", { idA, idB }),
  deleteHistory: (recordId: string) =>
    invoke<boolean>("delete_history", { recordId }),
  clearHistory: () => invoke<void>("clear_history"),
  version: () => invoke<string>("get_app_version"),
};

/** 订阅后端进度事件 */
export function onProgress(cb: (e: ProgressEvent) => void): Promise<UnlistenFn> {
  return listen<ProgressEvent>("magicclean://progress", (ev) => cb(ev.payload));
}