# 漫画视频库（MyLibrary）

Windows 桌面软件（**Tauri 2 + React + TypeScript + Tailwind**，后端 Rust），整理本地漫画和视频收藏。
需求、设计决定、开发顺序全在 [漫画视频库-交接说明.md](漫画视频库-交接说明.md)，设计稿在 `漫画视频库-设计稿.zip`。
**每个里程碑做完要停下来等用户测试确认，不要自己往下做**。界面语言：简体中文。

## 进度
- M0 最小验证：做完，用户测过（2026-12-10）。扫描 → SQLite → 封面网格 → `media://` 播视频（Range）→ 简易阅读器。
- M1 数据层：做完，用户测过（2026-12-10）。全部表 + FTS5、按卷序号认硬盘、增量扫描、搬家 / 改名后认回原来那一条。
- M2 漫画主线：做完，用户测过（2026-12-10）。首页（继续阅读、随机推荐）、详情页、完整阅读器（含放大）、阅读进度、设置页（快捷键、阅读器、显示、程序信息）。
- M3 视频主线：做完，用户测过（2026-12-10）。悬停预览、继续观看、自制播放器（〈 ▶ 〉、步长、速度、音量）、时间标记（单点 / 片段）、mpv 跳转、视频快捷键、返回上一页（history）。
- M4 名称与搜索：做完，用户测过（2026-12-10）。用户决定：从文件夹名生成标签、罗马字 si=shi 等拼法当成一样、用 lindera。
  统一写法 + 自动罗马字（names.rs）、名称和标签（catalog.rs）、搜索（search.rs）、从文件夹名生成标签（folder_tags.rs）、
  详情页显示 / 编辑（ItemNames、EditNamesDialog）、标签管理页（TagsPage）、名称显示顺序。
  注意：这个环境的 cargo 要关掉沙盒才连得上 crates.io（lindera 词典下载也要）。
- M5 筛选与收藏：做完，用户测过（2026-12-10）。多条件筛选（filter.rs、FilterPage）、收藏夹 / 智能收藏夹
  （collections.rs、CollectionsPage、AddToCollection）、首页多选批量编辑 + Ctrl+Z 撤销（batch.rs、BatchBar）、
  从库里移除（`item.hidden`，第 6 版资料库）。搜索框打 `作者:某人  -标签:全彩` 会直接打开筛选页。
- M6 来源与资料：做完，用户测过一部分、已提交（2026-12-11）；整批抓取还在进行。来源（sources.rs、SourcesSection）、按编号抓取 nhentai
  （fetch.rs、FetchDialog）、批量抓取（commands::fetch_batch，事件 `fetch://progress`，抓完列出全部 tag 让用户挑跳过）、
  设置的「资料抓取」（间隔、跳过清单）。扫描时名字开头有编号就自动记成来源。
  还没做：交接说明的「导入预览」（扫描后勾选再导入）—— 现在扫描直接导入。
  抓取状态记在 `source.fetched_at` / `fetch_error`（第 8 版）；批量遇到 429 等 60 秒重试一次。
  **暂时的**：首页（漫画）「还没抓到资料的」按钮（LibraryHome 的 `onlyUnfetched`、FilterQuery 的 `unfetched`），
  整批抓完、用户说不需要了就拿掉。测试要做旧版资料库用 `db::migrate_to(conn, 版本)`。

## 常用命令
```
npm run dev                                   # 开发版（Vite + tauri dev）
cd src-tauri && cargo test                    # Rust 测试（tests/scan.rs 模拟搬家、改名、复制、离线）
cd src-tauri && cargo run --example scan_dir -- <文件夹> <manga|video> [资料目录]   # 不开窗口单独测扫描
npm run typecheck
```

## 约定
- **Commit 讯息：1 行主题 + 最多 5 条 `- ` 要点（中文），不加 Co-Authored-By 署名行。**
  推送账户固定 Shinyleaf798（本仓库的 remote URL 和 `credential.https://github.com.username` 已设好）。
- 前端只通过 [src/api.ts](src/api.ts) 调后端。**加一个指令要改三处**：`src-tauri/build.rs` 的 `COMMANDS`、
  `src-tauri/capabilities/default.json`、`src-tauri/src/lib.rs` 的 `generate_handler!`（和 ModShelf 同一套）。
- 配色只在 [src/styles.css](src/styles.css) 的 `@theme` 里改；淡入动画是 `animate-fade-in`（也定义在那里）。
- 换画面一律用 `App.tsx` 的 `go(view)`（会记一笔 `history.pushState`），返回用 `back()`（= `history.back()`）：
  鼠标侧键、Alt + ← 也能返回。阅读器开着也记在历史里（后退 = 关阅读器）。
- 分段按钮一律用 [Segmented.tsx](src/components/Segmented.tsx)（选中的底色会滑过去），不要各自手写。
- 首页的排序、每行几部存在设置的 `home`（漫画、视频各自记）；页码和捲动位置记在内存，进详情页再回来会恢复。
- CSP 只写在 [index.html](index.html)；`vite.config.ts` 只在开发时放宽 inline script。
- 数据库改表：在 `src-tauri/src/db.rs` 的 `MIGRATIONS` **后面加新脚本**，不改旧的。
- 数据库连接每次用每次开（WAL），不共用 `Mutex<Connection>`；扫描线程池不碰数据库，结果经 channel 回扫描线程写入。
- 扫描（`scan.rs`）不依赖 Tauri，进度用回调送出，方便单独测试。增量扫描的六种情况写在 `scan.rs` 开头的表里。
- **路径一律存「volume_id + 相对硬盘根目录的路径（/ 分隔）」**，要用时用 `library::Mounts` 换成现在的盘符
  （`volume::join`）。硬盘认法见 `volume.rs`：本机 / 外接是 `serial:<文件系统>-<卷序号>`，NAS 是 `unc:<共享>`。
- 扫描时找不到的作品只标 `missing_since`（列表不显示），**不删**；目录本身不在（硬盘没接）时扫描直接报错，什么都不标。
- 作品显示名：有 `item_title` 的中文标题就用，没有就用 `item.name`（文件 / 文件夹名）。四语言和显示顺序是 M4。
- 前端设置用 [src/settings.ts](src/settings.ts) 的 `useSetting(key, 默认值)`，存在 `setting` 表；能用的键列在 `commands.rs` 的 `SETTING_KEYS`。
- 阅读器：模式、缩放、倍率、预载、点击翻页、默认方向是全局设置（`reader`，读的时候一律经过 `useReaderPrefs()` 整理旧值）。
  `item_manga.direction` 是 NULL = 跟着默认方向（左→右）；只有在阅读器里切换过的才存值。
  双页时第 1 页单独，之后 (2,3)、(4,5)……放大最小 1.0×。点画面按左半边 / 右半边翻页。
  顶栏和底栏平常藏起来，鼠标靠近上下边缘或按右键才显示，离开后过 `hideDelay` 秒（默认 2.5）才收起；
  收起时左上角显示「页数 / 总页数」。齿轮打开简易设置面板；全屏只有快捷键（F），没有按钮。打开时锁住 `<html>` 的捲动。
- 快捷键在 [src/keys.ts](src/keys.ts)：动作分组 `ACTION_GROUPS`（reader / video）+ 默认按键，存在设置的 `keys`；
  设置页自动列出所有动作。**同一组里**一个键只能一个动作，不同组可以重复。新功能要快捷键就加进去，不要在组件里写死。
- 名称：存 `value`（显示）+ `value_norm`（统一写法，搜索用，规则在 names.rs 开头）。文件名也有 `item.name_norm`。
  作品显示的标题在后端按 setting `names` 的顺序挑（`commands::item_select`）；实体名称在前端挑（`names.ts`）。
  罗马字 `is_auto = 1` 是自动生成的，使用者改过就是 0，重新生成不覆盖。catalog.rs 的函数用 `in_tx`：已经在交易里就沿用。
- **漫画和视频的标签分开**（用户决定，2026-12-10）：`entity.scope` = manga / video，同名也是两个标签。
  新建、查找、提示、合并都要带 scope；漫画的标签不能连到视频上（`catalog::link` 会拒绝）。
  第 5 版以前共用的，开软件时 `catalog::split_mixed_scopes` 会拆开。
- **所有列出作品的查询都要加 `i.hidden = 0 AND i.missing_since IS NULL`**（从库里移除的、扫描时找不到文件的）。只有 `get_item`（打开单一作品）不过滤。
  找不到的不删、只从列表拿掉，之后扫到同一个文件（指纹）自动回来（用户决定 2026-12-11；M7 有 info.json 后再考虑像 ModShelf 那样真的删除）。
  设置页「已移除的作品」（`list_hidden_items` / `unhide_items`）可以放回库里；扫描不会改 `hidden`。
- 批量编辑的撤销只记最后一次（setting 的 `undo_batch`，前端设不到）。Ctrl+Z 在 App.tsx，焦点在输入框时让给输入框。
- 筛选页改条件用 `replace(view)`（不多记一笔历史）；详情页的标签点了是「选取」，再「同时搜索这 N 个条件」。
- 种类 **parody =「作品」**（出自哪部动漫 / 游戏，例如 FGO）和 **series =「系列」**（同一部作品分好几集）分开（用户决定，2026-12-10）。
  M6 从 nhentai 抓的 parodies 填到「作品」。第 7 版资料库用 `-- @foreign_keys_off` 重建了 entity 表（db.rs 有说明）。
- **不用「语言」「分类」**（用户决定，2026-12-10：只收中文作品）。界面不显示（`names.ts` 的 `KINDS_FOR`），
  批量编辑也没有「设置语言」；数据库和后端还认得这两种（batch.rs 的 SetLanguage 留着没用）。M6 抓资料时跳过语言；nhentai 的分类（同人志、商业漫画…）要的话当成普通「标签」填，不另开种类（到 M6 再跟用户确认）。
- nhentai：旧 API（/api/gallery）已停用，用 **v2**：`GET /api/v2/galleries/{id}`，匿名可用，要浏览器 User-Agent。
  对应：artist → 作者；group →「社团」（第 13 版加的种类，用户决定 2026-12-11）；parody → 作品（original →「原创」）；character → 角色；tag → 标签（中文对照在
  `src-tauri/src/tag_zh.json`，改这里不用改代码）；language、category 不要。冲突不覆盖；跳过清单在 setting `fetch`。
  名字对不上时（例如 `sousou no frieren` vs 文件夹来的「葬送的福利连」）：同种类里抓到的对不上的只有一个、作品原本的也只有一个
  → 当成同一个（fetch.rs 的 `pair_with_existing`，作者 / 作品 / 系列 / 角色，标签不猜）。已经重复的在标签页有
  「可能是同一个」合并建议（catalog::merge_suggestions：一边只有中日文名、一边只有英文 / 罗马字，作品完全重叠）。
  标题照网站完整存，括号都留着（用户决定 2026-12-11）：日文大标题 → ja，英文大标题 → ja-Latn；
  中文标题从英文标题「|」后面汉化组加的那段拿（`catalog::zh_from_english`，原本没有中文才默认勾）。
  大标题照设置 `names.titleLang`（罗马字 默认 / 日文 / 中文，自动生成的罗马字不算），没有就照名称顺序，再没有才用文件夹名；
  `names.titleStyle = short` 时经过 SQL 函数 `short_title`（db::open 注册，`catalog::short_title`：取「|」前面、去括号），
  简短版不存，显示时算（用户决定 2026-12-11）。`Title.short` 只给详情页显示用。
  以前存的去掉括号的简短版，再抓时默认换成完整的（不算冲突）。`item_title.full`（第 9 版）、`item.title_lang`（第 11 版，第 12 版清空）已经不用。
  HTTP 用 ureq + native-tls，证书用 Windows 系统的（`RootCerts::PlatformVerifier`），ureq 自带的根证书清单在这台电脑验证不过。
- 从文件夹名生成标签的规则表在 `folder_tags.rs` 的 `RULES`（作者系列 / 动漫系列 / 标签系列）。
  已知不完美：「动漫系列/某作品/下一层」一律当角色（「动漫系列/X」本身是「作品」），其实有些是作者 / 社团 —— 目前只能在标签管理页删掉重建（还不能改种类）。
- 视频：悬停预览是 12 帧雪碧图 `thumbs/sprites/<指纹>.jpg`（扫描时做；没有的话 `media://sprite/{id}` 第一次要时当场做）。
  做法是 12 次「先 -ss 跳过去再截一帧」，不用 fps+tile（那样要解码整部片）。时间标记截图在 `thumbs/markers/<id>.jpg`。
  视频设置（步长、音量、标记列表展开）存在设置的 `video`。相关视频暂时是「同一个文件夹」，M4/M5 后改成按共同标签。
  视频快捷键默认 ← / A 后退、→ / D 快进（交接说明写的是 B，看起来是笔误，用了 D）。
- 资料目录：开发版 `.dev-data/`（项目里），正式版 `%APPDATA%\MyLibrary`。缩略图按指纹命名。
- 外部程序：ffmpeg/ffprobe 在 `G:\Programming\ffmpeg\<版本>\bin\`，mpv 在 `G:\Programming\mpv\`（`tools.rs`，M7 改成设置项）。
- `E:\Seed\真人视频\AI换脸` 不处理（用户说只是测试用的照片）。

## 还没做的 / 临时做法
- 2026-12-11 用户决定清空数据库重来（旧的留在 `.dev-data/library.db.bak-2026-12-11`），设置和时间标记也不要了。
  重来时不跑「从文件夹名生成标签」（用户觉得没必要），只靠扫描认编号 + 按编号抓资料。
- 硬盘名称用的是卷标（例如 E 盘是「SPA60」），改名成「HDD-01」要等 M7 的设置页。
- 跨硬盘搬家（HDD → NAS）：原来的硬盘**没接上**时没办法确认原位还在不在，会先算成「可能重复」。
- M1 的迁移把 M0 的测试资料删掉重建了，目录要重新加一次（缩略图按指纹命名，会直接沿用）。
- 视频页用浏览器自带控制栏；〈 ▶ 〉播放器、时间标记是 M3。
- 详情页的四语言名称、标签（M4）、收藏夹（M5）、来源和抓取（M6）先放占位，按钮点不了。
- zip 里没标 UTF-8 的日文文件名会被解成 CP437 乱码（只影响显示，读页正常），ModShelf 的 `entry_name` 有解法。
