// 平台信息工具：get_os 结果缓存 + 各平台文案适配
import { api } from "../api";

let cached: string | null = null;

/** 当前平台标识（windows / macos / linux），结果缓存 */
export async function getOS(): Promise<string> {
  if (cached === null) {
    try {
      cached = await api.os();
    } catch {
      cached = "windows"; // 兜底：与开发主平台一致
    }
  }
  return cached;
}

/** 回收站在各平台的常用称呼 */
export function trashLabel(os: string): string {
  return os === "macos" ? "废纸篓" : "回收站";
}

/** 启动项来源的展示文案 */
export function startupSourceLabel(source: string): string {
  switch (source) {
    case "registry":
      return "注册表";
    case "folder":
      return "启动文件夹";
    case "launchagent":
      return "LaunchAgent";
    case "autostart":
      return "自启动";
    default:
      return source;
  }
}

/** 启动项来源是否基于文件（可「打开所在文件夹」） */
export function isFileBasedStartup(source: string): boolean {
  return source !== "registry";
}

/** 各平台默认扫描根目录 */
export function defaultRoot(os: string): string {
  return os === "windows" ? "C:\\" : "/";
}

/** 各平台默认用户数据目录（重复文件扫描起点） */
export function defaultUsersDir(os: string): string {
  if (os === "windows") return "C:\\Users";
  if (os === "macos") return "/Users";
  return "/home";
}