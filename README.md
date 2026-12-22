# MagicClean

系统垃圾清理与磁盘空间分析工具，基于 [Tauri 2](https://v2.tauri.app/) + [Vue 3](https://vuejs.org/) + [Rust](https://www.rust-lang.org/) 构建，体积小、速度快、全并行扫描。

## 界面预览

| 仪表盘 | 垃圾清理 |
| --- | --- |
| ![仪表盘](docs/screenshots/01-dashboard.png) | ![垃圾清理](docs/screenshots/02-junk.png) |
| **大文件查找** | **重复文件** |
| ![大文件查找](docs/screenshots/03-large-files.png) | ![重复文件](docs/screenshots/04-duplicates.png) |
| **磁盘占用分析** | **启动项管理** |
| ![磁盘占用分析](docs/screenshots/05-disk-usage.png) | ![启动项管理](docs/screenshots/06-startup.png) |
| **清理历史** | |
| ![清理历史](docs/screenshots/07-history.png) | |

## 功能特性

| 模块 | 说明 |
| --- | --- |
| 总览面板 | 各磁盘容量 / 已用 / 剩余一览，清理历史趋势 |
| 垃圾清理 | 按类别扫描（临时文件、回收站、系统日志、浏览器缓存等），支持移入回收站或直接删除 |
| 大文件查找 | 递归扫描指定目录，按大小排序定位巨型文件 |
| 重复文件查找 | 按大小分组 → 部分哈希（前 64KB）→ blake3 完整哈希两级比对，只保留高置信度结果 |
| 磁盘占用分析 | 交互式目录树，逐层下钻定位空间占用大户 |
| 启动项管理 | 列出开机自启项并支持移除 |
| 清理历史 | 每次清理自动记录，支持两条记录对比与删除 |

扫描与删除全程基于 rayon 线程池并行，系统调用精简，大目录（如 `%TEMP%`、用户目录）也能快速出结果。

## 技术栈

- **桌面框架**：Tauri 2（Rust 后端 + WebView 前端）
- **前端**：Vue 3（`<script setup>`）+ TypeScript + Vite
- **后端关键依赖**：`walkdir`（目录遍历）、`rayon`（并行）、`blake3`（哈希）、`winapi` / `winreg`（Windows 系统 API）、`sysinfo`（Unix 磁盘枚举）

## 平台支持

| 平台 | 状态 |
| --- | --- |
| Windows | ✅ 完整支持（官方安装包） |
| macOS | ✅ 代码支持（需在 Mac 上源码构建，垃圾清理/LaunchAgents 启动项/废纸篓） |
| Linux | ✅ 代码支持（需在 Linux 上源码构建，垃圾清理/XDG autostart 启动项/回收站） |

> macOS / Linux 的功能适配已完成（平台专属垃圾规则、回收站/废纸篓清理、launchd / XDG autostart 启动项管理、跨平台磁盘枚举），官方预编译安装包目前仍只发布 Windows 版；macOS / Linux 用户请克隆仓库后按下方构建说明在本机编译运行。

## 快速开始

### 环境要求

- [Node.js](https://nodejs.org/) 20+ 与 [pnpm](https://pnpm.io/)
- [Rust](https://rustup.rs/) stable 工具链
- Windows 额外需要：[Visual Studio Build Tools](https://visualstudio.microsoft.com/downloads/)（C++ 桌面开发工作负载，含 MSVC 链接器）与 [WebView2](https://developer.microsoft.com/microsoft-edge/webview2/)（Win10/11 一般已内置）

### 安装依赖

```bash
pnpm install
```

### 开发模式

```bash
pnpm tauri dev
```

启动 Vite 开发服务器并拉起桌面窗口，前端改动热更新。

### 构建安装包

```bash
pnpm tauri build
```

产物位于 `src-tauri/target/release/bundle/`（Windows 为 `.msi` / `.exe`，macOS 为 `.dmg` / `.app`，Linux 为 `.deb` / `.rpm` / `.AppImage`）。

## 项目结构

```
MagicClean/
├── src/                    # Vue 3 前端
│   ├── views/              # 各功能页面（总览/垃圾/大文件/重复文件/磁盘分析/启动项/历史）
│   ├── components/         # 通用组件
│   ├── api.ts              # Tauri 命令封装
│   └── types.ts            # 前后端共享类型
├── src-tauri/              # Rust 后端
│   ├── src/
│   │   ├── commands.rs     # Tauri 命令入口
│   │   ├── junk.rs         # 垃圾扫描规则与匹配器
│   │   ├── cleaner.rs      # 删除引擎（回收站优先）
│   │   ├── large_files.rs  # 大文件扫描
│   │   ├── duplicates.rs   # 重复文件两级哈希比对
│   │   ├── disk_usage.rs   # 磁盘占用分析
│   │   ├── startup.rs      # 启动项管理
│   │   ├── history.rs      # 清理历史记录
│   │   └── env.rs          # 环境工具（驱动器/路径展开等）
│   ├── Cargo.toml
│   └── tauri.conf.json     # Tauri 应用与打包配置
└── package.json
```

## 开发提示

- 前端类型检查：`pnpm build`（内含 `vue-tsc --noEmit`）
- 后端测试：`cd src-tauri && cargo test`
- 推荐 IDE：[VS Code](https://code.visualstudio.com/) + Vue - Official + [Tauri 扩展](https://marketplace.visualstudio.com/items?itemName=tauri-apps.tauri-vscode) + rust-analyzer

## 开源协议

[Apache License 2.0](LICENSE)