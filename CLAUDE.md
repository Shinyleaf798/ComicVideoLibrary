# 漫画视频库（MyLibrary）

Windows 桌面软件（**Tauri 2 + React + TypeScript + Tailwind**，后端 Rust），整理本地漫画和视频收藏。
需求、设计决定、开发顺序全在 [漫画视频库-交接说明.md](漫画视频库-交接说明.md)，设计稿在 `漫画视频库-设计稿.zip`。
**每个里程碑做完要停下来等用户测试确认，不要自己往下做**。界面语言：简体中文。

## 进度
- **M0 最小验证：做完，用户测过没问题**（2026-12-10）。下一步 M1 数据层。扫描 → SQLite → 封面网格 → `media://` 播视频（Range）→ 简易阅读器。

## 常用命令
```
npm run dev                                   # 开发版（Vite + tauri dev）
cd src-tauri && cargo test                    # Rust 单元测试
cd src-tauri && cargo run --example scan_dir -- <文件夹> <manga|video> [资料目录]   # 不开窗口单独测扫描
npm run typecheck
```

## 约定
- **Commit 讯息：1 行主题 + 最多 5 条 `- ` 要点（中文），不加 Co-Authored-By 署名行。**
  推送账户固定 Shinyleaf798（本仓库的 remote URL 和 `credential.https://github.com.username` 已设好）。
- 前端只通过 [src/api.ts](src/api.ts) 调后端。**加一个指令要改三处**：`src-tauri/build.rs` 的 `COMMANDS`、
  `src-tauri/capabilities/default.json`、`src-tauri/src/lib.rs` 的 `generate_handler!`（和 ModShelf 同一套）。
- 配色只在 [src/styles.css](src/styles.css) 的 `@theme` 里改。
- CSP 只写在 [index.html](index.html)；`vite.config.ts` 只在开发时放宽 inline script。
- 数据库改表：在 `src-tauri/src/db.rs` 的 `MIGRATIONS` **后面加新脚本**，不改旧的。
- 数据库连接每次用每次开（WAL），不共用 `Mutex<Connection>`；扫描线程池不碰数据库，结果经 channel 回扫描线程写入。
- 扫描（`scan.rs`）不依赖 Tauri，进度用回调送出，方便单独测试。
- 资料目录：开发版 `.dev-data/`（项目里），正式版 `%APPDATA%\MyLibrary`。缩略图按指纹命名。
- 外部程序：ffmpeg/ffprobe 在 `G:\Programming\ffmpeg\<版本>\bin\`，mpv 在 `G:\Programming\mpv\`（`tools.rs`，M7 改成设置项）。
- `E:\Seed\真人视频\AI换脸` 不处理（用户说只是测试用的照片）。

## M0 里的临时做法（之后要换）
- 用 `library_dir`（加进来的文件夹）代替交接说明的 `volume`（整块硬盘）；认硬盘、搬家后重新关联是 M1。
- 标题只有一个字段 `item.title`（文件 / 文件夹名），四语言是 M4。
- 视频页用浏览器自带控制栏；〈 ▶ 〉播放器、时间标记是 M3。阅读器只有单页右→左，其余是 M2。
- zip 里没标 UTF-8 的日文文件名会被解成 CP437 乱码（只影响显示，读页正常），ModShelf 的 `entry_name` 有解法。
