# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## 协作规范

- 所有描述使用中文
- 修改完成后**不要自动 git push**，除非用户明确要求推送，但是每次修改完后可以git commit（你自行决定是否需要）
- 用户使用中文交流，回复也使用中文

## 构建与运行命令

```bash
npm run tauri dev          # 启动完整开发环境（前端 + Rust 热重载）
npm run tauri build        # 生产构建（安装包 + 打包）
npm run build              # 仅前端构建（tsc + vite）
~/.cargo/bin/cargo check --manifest-path src-tauri/Cargo.toml  # 仅检查 Rust 编译，不完整构建
```

开发服务器端口为 1420（严格模式）。当前未配置测试框架和代码检查工具。

## 架构概述

ClipRay 是一个基于 **Tauri 2.x**（Rust 后端 + React 前端）构建的跨平台剪贴板管理器。前后端通过 Tauri IPC 通信（前端调用 `invoke`，Rust 端注册 command）。

### 数据流

```
系统剪贴板 → clipboard.rs（300ms 轮询，SHA256 去重） → mpsc 通道 → lib.rs（后台线程） → db.rs（SQLite WAL）
                                                                                                              ↓
前端（500ms 轮询） ← get_clips/search_clips ← db.rs
```

### 后端（Rust） — `src-tauri/src/`

- **lib.rs** — 应用入口。初始化插件（自启动、全局快捷键）、数据库，启动剪贴板监控线程，注册系统托盘。启动时从 `settings.json` 加载用户自定义快捷键。
- **clipboard.rs** — `ClipboardMonitor::start()` 创建轮询线程，每 300ms 检测剪贴板变化。发送 `ClipboardEvent::Text` 或 `ClipboardEvent::Image` 事件。`detect_clip_type()` 返回 `(类型, 语言)` — 语言检测支持 15+ 种编程语言。`PRIVACY_APPS` 列表过滤密码管理器内容。
- **commands.rs** — 所有 Tauri IPC 命令。`paste_clip` 检测到图片路径时使用 `arboard::set_image` 写入图片而非文本。`update_shortcut` 通过 `CurrentShortcut` 状态追踪当前快捷键。`render_snippet` 执行 `{{变量}}` 模板替换。
- **db.rs** — SQLite WAL 模式。管理 `clips` 和 `snippets` 两张表。`Clip` 和 `Snippet` 结构体使用 serde 序列化。图片以 PNG 文件存储在 `{app_data}/images/`，数据库中保存相对路径。`Database` 结构体持有 `conn: Mutex<Connection>` 和 `data_dir: PathBuf`。

### 前端 — `src/`

- **App.tsx** — 主组件。包含 `ClipItem`（单行列表项，带悬浮操作按钮）、`HighlightedCode`（highlight.js 语法高亮包装器）、`DetailPanel`（通过 `createPortal` 渲染的浮动详情面板）。全局键盘事件处理在根 div 上 — 输入框聚焦时跳过 Backspace/Delete 以允许搜索编辑。
- **hooks/useClips.ts** — 500ms 轮询（搜索时暂停），150ms 防抖搜索，置顶/删除使用乐观更新。
- **hooks/useTheme.ts** — 浅色/深色/跟随系统，持久化到 localStorage。
- **hooks/useLanguage.ts** — 中英文切换，封装 i18next。
- **components/Settings.tsx** — 语言、主题、快捷键录制（捕获组合键）、自启动开关。接收 `onOpenSnippets` 回调。
- **components/Snippets.tsx** — 分栏式模板管理器。左侧：可搜索列表。右侧：编辑器（名称、语言、标签、内容）。粘贴时使用 `prompt()` 进行变量替换。
- **i18n/en.ts, zh.ts** — 所有 UI 文案。`TranslationKeys` 类型从 `en.ts` 导出，确保类型安全。

### 关键约定

- TypeScript strict 模式，启用 `noUnusedLocals` 和 `noUnusedParameters`
- 路径别名：`@/*` 映射到 `./src/*`
- Tauri 命令：Rust 端返回 `Result<T, String>`，TypeScript 端使用 `invoke<T>()`
- 图片条目的 content 字段存储 `"images/{id}.png"` 相对路径；`get_image` 返回 base64 字符串
- 数据库文件位于 Tauri 应用数据目录：macOS `~/Library/Application Support/com.clipray.app/`
- `settings.json` 保存在应用数据目录，存储自定义快捷键配置
- macOS 专用代码使用 `#[cfg(target_os = "macos")]`，通过 `objc2-app-kit` 检测前台应用
