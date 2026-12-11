//! 前端能调用的指令（`#[tauri::command]`）。前端只通过 `src/api.ts` 调用这些。
//!
//! 全部写成 `async`：Tauri 2 的同步指令跑在主线程上，问一个断线的 NAS 或开一个对话框
//! 就会让整个窗口卡住；async 指令跑在背景的线程池里。

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;

use crate::error::{msg, now_s, AppError, AppResult};
use crate::library::{self, Mounts};
use crate::scan;
use crate::state::{AppState, ScanJob};
use crate::volume;

// ============================== 媒体库目录与扫描 ==============================

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryDir {
    id: i64,
    /// 现在的完整路径（硬盘没接上时是上次的路径）
    path: String,
    kind: String,
    volume_id: i64,
    volume_label: String,
    /// 硬盘现在有没有接上
    online: bool,
    item_count: i64,
    missing_count: i64,
    last_scan_at: Option<i64>,
    /// 正在扫描的就是这个目录
    scanning: bool,
}

/// 媒体库目录和在线状态。界面每 10 秒问一次，顺便更新「哪些硬盘接着」
#[tauri::command]
pub async fn list_library_dirs(state: State<'_, AppState>) -> AppResult<Vec<LibraryDir>> {
    let mounts = state.refresh_mounts()?;
    let scanning = state.scan_slot().as_ref().map(|j| j.dir_id);
    let conn = state.conn()?;
    // 目录底下的作品数：rel_path 以「目录/」开头（和 scan.rs 的 load_known 同一个条件）
    let mut stmt = conn.prepare(
        "SELECT d.id, d.rel_path, d.kind, d.last_scan_at, v.id, v.label, v.last_mount_path,
                COUNT(i.id), COUNT(i.missing_since)
         FROM library_dir d
         JOIN volume v ON v.id = d.volume_id
         LEFT JOIN item i ON i.volume_id = d.volume_id AND i.kind = d.kind AND i.hidden = 0
              AND (d.rel_path = '' OR i.rel_path = d.rel_path OR substr(i.rel_path, 1, length(d.rel_path) + 1) = d.rel_path || '/')
         GROUP BY d.id ORDER BY d.id",
    )?;
    let rows = stmt.query_map([], |r| {
        let id: i64 = r.get(0)?;
        let rel: String = r.get(1)?;
        let volume_id: i64 = r.get(4)?;
        let last_mount: String = r.get(6)?;
        let root = mounts.get(&volume_id).cloned().unwrap_or_else(|| PathBuf::from(last_mount));
        Ok(LibraryDir {
            id,
            path: volume::join(&root, &rel).to_string_lossy().into_owned(),
            kind: r.get(2)?,
            last_scan_at: r.get(3)?,
            volume_id,
            volume_label: r.get(5)?,
            online: mounts.contains_key(&volume_id),
            // 找不到文件的不在列表里显示，也不算进「几部」
            item_count: r.get::<_, i64>(7)? - r.get::<_, i64>(8)?,
            missing_count: r.get(8)?,
            scanning: scanning == Some(id),
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// 选文件夹的对话框由 Rust 打开（前端拿不到 dialog 插件的权限）
#[tauri::command]
pub async fn pick_folder(app: AppHandle) -> AppResult<Option<String>> {
    let picked = app.dialog().file().set_title("选择要加入媒体库的文件夹").blocking_pick_folder();
    Ok(picked.and_then(|p| p.into_path().ok()).map(|p| p.to_string_lossy().into_owned()))
}

/// 加一个目录并马上开始扫描。同一个文件夹加第二次就直接重新扫描。
#[tauri::command]
pub async fn add_library_dir(app: AppHandle, state: State<'_, AppState>, path: String, kind: String) -> AppResult<i64> {
    let id = library::add_dir(&state.conn()?, &PathBuf::from(&path), &kind)?;
    start_scan(&app, &state, id)?;
    Ok(id)
}

#[tauri::command]
pub async fn rescan_library_dir(app: AppHandle, state: State<'_, AppState>, id: i64) -> AppResult<()> {
    start_scan(&app, &state, id)
}

#[tauri::command]
pub async fn cancel_scan(state: State<'_, AppState>) -> AppResult<()> {
    if let Some(job) = state.scan_slot().as_ref() {
        job.cancel.store(true, Ordering::Relaxed);
    }
    Ok(())
}

/// 开一个新线程跑扫描，马上返回；进度通过 `scan://progress` 事件送给前端
fn start_scan(app: &AppHandle, state: &AppState, dir_id: i64) -> AppResult<()> {
    // 扫描前重新看一次硬盘：刚接上的、换了盘符的都要算进来
    let mounts = state.refresh_mounts()?;
    let target = library::scan_target(&state.conn()?, dir_id, &mounts)?;
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut slot = state.scan_slot();
        if slot.is_some() {
            return Err(msg("正在扫描另一个目录，等它完成或取消后再试"));
        }
        *slot = Some(ScanJob { dir_id, cancel: Arc::clone(&cancel) });
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        let report = |p: &scan::ScanProgress| {
            let _ = app.emit("scan://progress", p);
        };
        scan::run(&state.paths, &state.tools, &target, &mounts, &cancel, &report);
        // 不管成功、出错还是取消，都要把「正在扫描」清掉
        *state.scan_slot() = None;
    });
    Ok(())
}

// ============================== 浏览 ==============================

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemSummary {
    id: i64,
    kind: String,
    title: String,
    format: String,
    has_thumb: bool,
    /// 硬盘接着、文件也在 → 能打开
    online: bool,
    /// 扫描时找不到文件（搬走了或删掉了），记录和标签还在
    missing: bool,
    volume_label: String,
    page_count: Option<i64>,
    read_page: Option<i64>,
    duration_s: Option<f64>,
    width: Option<i64>,
    height: Option<i64>,
    /// 视频看到第几秒
    watched_s: Option<f64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemPage {
    items: Vec<ItemSummary>,
    total: i64,
}

/// 共用的 SELECT：作品 + 漫画 / 视频专属字段 + 所在硬盘。
/// 标题按「显示语言顺序」挑第一个有的，都没有就用文件名（catalog::title_sql）
pub(crate) fn item_select(conn: &rusqlite::Connection) -> String {
    ITEM_SELECT.replace("__TITLE__", &crate::catalog::item_title_sql(conn))
}

const ITEM_SELECT: &str = "
    SELECT i.id, i.kind, __TITLE__ AS title,
           i.format, i.has_thumb, i.volume_id, i.missing_since IS NOT NULL, v.label,
           m.page_count, m.read_page, vi.duration_s, vi.width, vi.height, vi.watched_s
    FROM item i
    JOIN volume v ON v.id = i.volume_id
    LEFT JOIN item_manga m ON m.item_id = i.id
    LEFT JOIN item_video vi ON vi.item_id = i.id";

fn summary_from_row(r: &rusqlite::Row, mounts: &Mounts) -> rusqlite::Result<ItemSummary> {
    let missing: bool = r.get(6)?;
    Ok(ItemSummary {
        id: r.get(0)?,
        kind: r.get(1)?,
        title: r.get(2)?,
        format: r.get(3)?,
        has_thumb: r.get(4)?,
        online: mounts.contains_key(&r.get::<_, i64>(5)?) && !missing,
        missing,
        volume_label: r.get(7)?,
        page_count: r.get(8)?,
        read_page: r.get(9)?,
        duration_s: r.get(10)?,
        width: r.get(11)?,
        height: r.get(12)?,
        watched_s: r.get(13)?,
    })
}

/// 排序只能是这几种之一，不把前端送来的字符串直接拼进 SQL
fn sort_sql(sort: &str) -> &'static str {
    match sort {
        "title" => "title COLLATE NOCASE, i.id",
        "opened" => "i.open_count DESC, i.last_opened_at DESC, i.id DESC",
        _ => "i.added_at DESC, i.id DESC",
    }
}

#[tauri::command]
pub async fn list_items(
    state: State<'_, AppState>,
    kind: String,
    page: u32,
    page_size: u32,
    sort: String,
) -> AppResult<ItemPage> {
    let order = sort_sql(&sort);
    let page_size = page_size.clamp(1, 500) as i64;
    let offset = page.saturating_sub(1) as i64 * page_size;
    let mounts = state.mounts();
    let conn = state.conn()?;
    let sel = item_select(&conn);
    let total: i64 = conn.query_row("SELECT COUNT(*) FROM item WHERE kind = ?1 AND hidden = 0 AND missing_since IS NULL", [&kind], |r| r.get(0))?;
    let mut stmt = conn.prepare(&format!("{sel} WHERE i.hidden = 0 AND i.missing_since IS NULL AND i.kind = ?1 ORDER BY {order} LIMIT ?2 OFFSET ?3"))?;
    let items = stmt
        .query_map((&kind, page_size, offset), |r| summary_from_row(r, &mounts))?
        .collect::<Result<_, _>>()?;
    Ok(ItemPage { items, total })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemDetail {
    #[serde(flatten)]
    summary: ItemSummary,
    /// 现在的完整路径（硬盘没接上时是上次的路径）
    path: String,
    size: i64,
    fingerprint: String,
    /// 显示用的位置：`SPA60 : /Seed/漫画/作品`
    location: String,
    codec: Option<String>,
    playable_inline: Option<bool>,
    added_at: i64,
    last_opened_at: Option<i64>,
    open_count: i64,
    rating: Option<i64>,
    /// 这部漫画自己的阅读方向：rtl / ltr；None = 没设过，跟着阅读器设置里的默认方向
    direction: Option<String>,
}

#[tauri::command]
pub async fn get_item(state: State<'_, AppState>, id: i64) -> AppResult<ItemDetail> {
    let mounts = state.mounts();
    let conn = state.conn()?;
    let sel = item_select(&conn);
    // 先拿和列表一样的那些字段……
    let summary = conn
        .query_row(&format!("{sel} WHERE i.id = ?1"), [id], |r| summary_from_row(r, &mounts))
        .map_err(|_| msg("找不到这个作品"))?;
    // ……再拿详情页才要的
    conn.query_row(
        "SELECT i.volume_id, v.last_mount_path, i.rel_path, i.size, i.fingerprint, i.added_at, i.open_count,
                vi.codec, vi.playable_inline, v.label, i.last_opened_at, i.rating, m.direction
         FROM item i JOIN volume v ON v.id = i.volume_id
         LEFT JOIN item_video vi ON vi.item_id = i.id LEFT JOIN item_manga m ON m.item_id = i.id
         WHERE i.id = ?1",
        [id],
        |r| {
            let root = mounts.get(&r.get::<_, i64>(0)?).cloned().unwrap_or_else(|| PathBuf::from(r.get::<_, String>(1).unwrap_or_default()));
            let rel: String = r.get(2)?;
            Ok(ItemDetail {
                summary,
                path: volume::join(&root, &rel).to_string_lossy().into_owned(),
                location: format!("{} : /{rel}", r.get::<_, String>(9)?),
                last_opened_at: r.get(10)?,
                rating: r.get(11)?,
                direction: r.get(12)?,
                size: r.get(3)?,
                fingerprint: r.get(4)?,
                added_at: r.get(5)?,
                open_count: r.get(6)?,
                codec: r.get(7)?,
                playable_inline: r.get(8)?,
            })
        },
    )
    .map_err(AppError::from)
}

// ============================== 阅读 / 播放 ==============================

/// 打开作品时记一笔（统计和「从没打开过」要用）
#[tauri::command]
pub async fn mark_opened(state: State<'_, AppState>, id: i64) -> AppResult<()> {
    state.conn()?.execute(
        "UPDATE item SET last_opened_at = ?1, open_count = open_count + 1 WHERE id = ?2",
        (now_s(), id),
    )?;
    Ok(())
}

/// 用 mpv 打开视频，`start_s` 给了就从那一秒开始
#[tauri::command]
pub async fn open_external(state: State<'_, AppState>, id: i64, start_s: Option<f64>) -> AppResult<()> {
    let mpv = state.tools.mpv.clone().ok_or_else(|| msg("找不到 mpv：请把 mpv 装到 G:\\Programming\\mpv 或加进 PATH"))?;
    let path = crate::protocol::item_path(&state, id)?.1;
    let mut cmd = std::process::Command::new(mpv);
    if let Some(s) = start_s {
        cmd.arg(format!("--start={s:.1}"));
    }
    cmd.arg(path).spawn()?;
    Ok(())
}

// ============================== 首页：继续阅读、随机推荐 ==============================

/// 继续阅读 / 继续观看：看到一半的，最近看的在前。
/// - 漫画：不是第 1 页、也还没读完
/// - 视频：看了 10 秒以上、还没看到最后 5%
#[tauri::command]
pub async fn continue_items(state: State<'_, AppState>, kind: String, limit: u32) -> AppResult<Vec<ItemSummary>> {
    let mounts = state.mounts();
    let conn = state.conn()?;
    let sel = item_select(&conn);
    let halfway = if kind == "video" {
        "vi.watched_s >= 10 AND (vi.duration_s IS NULL OR vi.watched_s < vi.duration_s * 0.95)"
    } else {
        "m.read_page > 1 AND m.read_page < m.page_count"
    };
    let sql = format!(
        "{sel} WHERE i.hidden = 0 AND i.kind = ?1 AND i.missing_since IS NULL AND {halfway}
         ORDER BY i.last_opened_at DESC LIMIT ?2"
    );
    let mut stmt = conn.prepare(&sql)?;
    let items = stmt.query_map((&kind, limit.min(50)), |r| summary_from_row(r, &mounts))?.collect::<Result<_, _>>()?;
    Ok(items)
}

/// 随机推荐：**优先挑从没打开过的**（交接说明的统计页：「随机推荐优先从这里挑」），不够再从其余的补。
/// `exclude`：不要抽到这些（5 部加到 10 部时，前 5 部已经在画面上了，只补抽后面 5 部）
#[tauri::command]
pub async fn random_items(
    state: State<'_, AppState>,
    kind: String,
    count: u32,
    exclude: Option<Vec<i64>>,
) -> AppResult<Vec<ItemSummary>> {
    let mounts = state.mounts();
    let conn = state.conn()?;
    let sel = item_select(&conn);
    // 排除的 id 用 JSON 阵列传进去，SQL 里用 json_each 展开 —— 不用自己拼一串 ?,?,?
    let exclude = serde_json::to_string(&exclude.unwrap_or_default()).unwrap_or_else(|_| "[]".into());
    let sql = format!(
        "{sel} WHERE i.hidden = 0 AND i.kind = ?1 AND i.missing_since IS NULL
           AND i.id NOT IN (SELECT value FROM json_each(?3))
         ORDER BY i.open_count > 0, random() LIMIT ?2"
    );
    let mut stmt = conn.prepare(&sql)?;
    let items =
        stmt.query_map((&kind, count.min(50), &exclude), |r| summary_from_row(r, &mounts))?.collect::<Result<_, _>>()?;
    Ok(items)
}

// ============================== 漫画：进度、方向、评分 ==============================

/// 记下读到第几页（从 1 开始）。阅读器翻页后过一会儿自动调用
#[tauri::command]
pub async fn save_read_progress(state: State<'_, AppState>, id: i64, page: i64) -> AppResult<()> {
    state.conn()?.execute(
        "UPDATE item_manga SET read_page = max(1, min(?1, page_count)) WHERE item_id = ?2",
        (page, id),
    )?;
    Ok(())
}

/// 这部漫画的阅读方向（在阅读器里切换时调用；没切换过的跟着默认方向）
#[tauri::command]
pub async fn set_manga_direction(state: State<'_, AppState>, id: i64, direction: String) -> AppResult<()> {
    if direction != "rtl" && direction != "ltr" {
        return Err(msg("阅读方向只能是 rtl 或 ltr"));
    }
    state.conn()?.execute("UPDATE item_manga SET direction = ?1 WHERE item_id = ?2", (&direction, id))?;
    Ok(())
}

/// 我的评分：1–5 星，None = 清除
#[tauri::command]
pub async fn set_rating(state: State<'_, AppState>, id: i64, rating: Option<i64>) -> AppResult<()> {
    if rating.is_some_and(|r| !(1..=5).contains(&r)) {
        return Err(msg("评分是 1 到 5 星"));
    }
    state.conn()?.execute("UPDATE item SET rating = ?1 WHERE id = ?2", (rating, id))?;
    Ok(())
}

/// 在资源管理器里打开所在的文件夹，并选中这个作品
#[tauri::command]
pub async fn show_in_folder(state: State<'_, AppState>, id: i64) -> AppResult<()> {
    let path = crate::protocol::item_path(&state, id)?.1;
    // `explorer /select,"<路径>"`：路径有空格时，Rust 的 .arg() 会把整段包成 "/select,…"，
    // explorer 不认得那种写法，就打开默认的「文档」。所以自己组：/select, 在引号外、路径在引号里，斜线一律用 \
    use std::os::windows::process::CommandExt;
    let path = path.to_string_lossy().replace('/', "\\");
    std::process::Command::new("explorer").raw_arg(format!("/select,\"{path}\"")).spawn()?;
    Ok(())
}

// ============================== 设置 ==============================

/// 前端能存的设置。只收这几个键，内容由前端自己决定（JSON）
const SETTING_KEYS: &[&str] = &[
    "reader", // 阅读器：单页 / 双页 / 条漫、缩放方式、倍率、预载、点击翻页区域
    "home",   // 首页：随机推荐几部、要不要显示继续阅读
    "keys",   // 快捷键：{ 动作: [按键, …] }（见前端 src/keys.ts）
    "video",  // 视频：快进 / 后退步长、音量、时间标记列表要不要展开
    "names",  // 名称显示语言顺序：{"order": ["zh", "ja", "ja-Latn", "en"]}（见 catalog.rs）
    "fetch",  // 资料抓取：{"interval": 3, "skipTags": [...]}（见 fetch.rs）
];

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    version: String,
    data_dir: String,
    db_file: String,
    thumbs_dir: String,
    /// 找不到就是 None（设置页显示「找不到」）
    ffmpeg: Option<String>,
    ffprobe: Option<String>,
    mpv: Option<String>,
}

/// 设置页的「程序信息」：版本、资料放在哪、外部程序找到了没有
#[tauri::command]
pub async fn get_app_info(app: AppHandle, state: State<'_, AppState>) -> AppResult<AppInfo> {
    let text = |p: &std::path::Path| p.to_string_lossy().into_owned();
    Ok(AppInfo {
        version: app.package_info().version.to_string(),
        data_dir: text(&state.paths.data_dir),
        db_file: text(&state.paths.db_file),
        thumbs_dir: text(&state.paths.thumbs_dir),
        ffmpeg: state.tools.ffmpeg.as_deref().map(text),
        ffprobe: state.tools.ffprobe.as_deref().map(text),
        mpv: state.tools.mpv.as_deref().map(text),
    })
}

/// 全部设置：{ 键: 值 }
#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> AppResult<serde_json::Map<String, serde_json::Value>> {
    let conn = state.conn()?;
    let mut stmt = conn.prepare("SELECT key, value_json FROM setting")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    let mut out = serde_json::Map::new();
    for row in rows {
        let (key, json) = row?;
        // 存坏了的就当没存过，不让整个设置读不出来
        if let Ok(value) = serde_json::from_str(&json) {
            out.insert(key, value);
        }
    }
    Ok(out)
}

#[tauri::command]
pub async fn set_setting(state: State<'_, AppState>, key: String, value: serde_json::Value) -> AppResult<()> {
    if !SETTING_KEYS.contains(&key.as_str()) {
        return Err(msg(format!("不认识的设置：{key}")));
    }
    state.conn()?.execute(
        "INSERT INTO setting (key, value_json) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value_json = excluded.value_json",
        (&key, value.to_string()),
    )?;
    Ok(())
}

// ============================== 视频：观看进度、相关视频 ==============================

/// 记下看到第几秒（播放中每隔几秒、暂停、离开页面时调用）
#[tauri::command]
pub async fn save_watch_progress(state: State<'_, AppState>, id: i64, seconds: f64) -> AppResult<()> {
    state.conn()?.execute("UPDATE item_video SET watched_s = max(0, ?1) WHERE item_id = ?2", (seconds, id))?;
    Ok(())
}

/// 相关视频。交接说明要「按共同标签排序」，但标签在 M4 / M5 才有；
/// 现在先给同一个文件夹里的其他视频（大多是同一个作者 / 系列）
#[tauri::command]
pub async fn related_items(state: State<'_, AppState>, id: i64, limit: u32) -> AppResult<Vec<ItemSummary>> {
    let mounts = state.mounts();
    let conn = state.conn()?;
    let sel = item_select(&conn);
    let (kind, volume_id, rel): (String, i64, String) = conn
        .query_row("SELECT kind, volume_id, rel_path FROM item WHERE id = ?1", [id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
        .map_err(|_| msg("找不到这个作品"))?;
    // 所在文件夹（rel_path 去掉最后一段）
    let folder = rel.rsplit_once('/').map(|(dir, _)| dir.to_owned()).unwrap_or_default();
    let sql = format!(
        "{sel} WHERE i.hidden = 0 AND i.missing_since IS NULL AND i.kind = ?1 AND i.volume_id = ?2 AND i.id <> ?3
           AND (?4 = '' OR substr(i.rel_path, 1, length(?4) + 1) = ?4 || '/')
           -- 只要这一层，不要子文件夹里的：剩下的路径里不能再有 /
           AND instr(CASE WHEN ?4 = '' THEN i.rel_path ELSE substr(i.rel_path, length(?4) + 2) END, '/') = 0
         ORDER BY i.name COLLATE NOCASE LIMIT ?5"
    );
    let mut stmt = conn.prepare(&sql)?;
    let items = stmt
        .query_map((&kind, volume_id, id, &folder, limit.min(50)), |r| summary_from_row(r, &mounts))?
        .collect::<Result<_, _>>()?;
    Ok(items)
}

// ============================== 视频：时间标记 ==============================

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Marker {
    id: i64,
    item_id: i64,
    start_s: f64,
    /// 有值 = 片段（进度条上整段高亮）；None = 单点
    end_s: Option<f64>,
    label: String,
    has_thumb: bool,
}

fn check_range(start_s: f64, end_s: Option<f64>) -> AppResult<()> {
    if !start_s.is_finite() || start_s < 0.0 {
        return Err(msg("开始时间不对"));
    }
    if end_s.is_some_and(|e| !e.is_finite() || e <= start_s) {
        return Err(msg("结束时间要比开始时间晚"));
    }
    Ok(())
}

/// 截标记的图（视频要在线、要有 ffmpeg）；截不到就算了，列表里显示时间就好
fn grab_marker_thumb(state: &AppState, item_id: i64, marker_id: i64, at_s: f64) -> bool {
    let Some(ffmpeg) = state.tools.ffmpeg.as_ref() else { return false };
    let Ok((_, path, _)) = crate::protocol::item_path(state, item_id) else { return false };
    let out = crate::media::marker_thumb_path(&state.paths.thumbs_dir, marker_id);
    crate::media::make_marker_thumb(ffmpeg, &path, at_s, &out).is_ok()
}

fn read_marker(conn: &rusqlite::Connection, id: i64) -> AppResult<Marker> {
    Ok(conn.query_row(
        "SELECT id, item_id, start_s, end_s, label, thumb_path IS NOT NULL FROM marker WHERE id = ?1",
        [id],
        |r| {
            Ok(Marker {
                id: r.get(0)?,
                item_id: r.get(1)?,
                start_s: r.get(2)?,
                end_s: r.get(3)?,
                label: r.get(4)?,
                has_thumb: r.get(5)?,
            })
        },
    )?)
}

#[tauri::command]
pub async fn list_markers(state: State<'_, AppState>, item_id: i64) -> AppResult<Vec<Marker>> {
    let conn = state.conn()?;
    let mut stmt = conn.prepare("SELECT id FROM marker WHERE item_id = ?1 ORDER BY start_s, id")?;
    let ids: Vec<i64> = stmt.query_map([item_id], |r| r.get(0))?.collect::<Result<_, _>>()?;
    ids.into_iter().map(|id| read_marker(&conn, id)).collect()
}

/// 加一个标记，顺便截一张图
#[tauri::command]
pub async fn add_marker(
    state: State<'_, AppState>,
    item_id: i64,
    start_s: f64,
    end_s: Option<f64>,
    label: String,
) -> AppResult<Marker> {
    check_range(start_s, end_s)?;
    let conn = state.conn()?;
    conn.execute(
        "INSERT INTO marker (item_id, start_s, end_s, label, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        (item_id, start_s, end_s, label.trim(), now_s()),
    )?;
    let id = conn.last_insert_rowid();
    if grab_marker_thumb(&state, item_id, id, start_s) {
        conn.execute("UPDATE marker SET thumb_path = ?1 WHERE id = ?2", (format!("markers/{id}.jpg"), id))?;
    }
    read_marker(&conn, id)
}

/// 改标记的名称 / 时间；开始时间变了就重新截图
#[tauri::command]
pub async fn update_marker(
    state: State<'_, AppState>,
    id: i64,
    start_s: f64,
    end_s: Option<f64>,
    label: String,
) -> AppResult<Marker> {
    check_range(start_s, end_s)?;
    let conn = state.conn()?;
    let old = read_marker(&conn, id)?;
    conn.execute(
        "UPDATE marker SET start_s = ?1, end_s = ?2, label = ?3 WHERE id = ?4",
        (start_s, end_s, label.trim(), id),
    )?;
    if (old.start_s - start_s).abs() > 0.05 && grab_marker_thumb(&state, old.item_id, id, start_s) {
        conn.execute("UPDATE marker SET thumb_path = ?1 WHERE id = ?2", (format!("markers/{id}.jpg"), id))?;
    }
    read_marker(&conn, id)
}

#[tauri::command]
pub async fn delete_marker(state: State<'_, AppState>, id: i64) -> AppResult<()> {
    state.conn()?.execute("DELETE FROM marker WHERE id = ?1", [id])?;
    let _ = std::fs::remove_file(crate::media::marker_thumb_path(&state.paths.thumbs_dir, id));
    Ok(())
}

// ============================== M4：名称、标签、搜索 ==============================

use crate::catalog::{self, Entity, NameInput, Title};

#[tauri::command]
pub async fn list_entities(state: State<'_, AppState>, scope: String, kind: Option<String>) -> AppResult<Vec<Entity>> {
    catalog::list_entities(&state.conn()?, &scope, kind.as_deref())
}

#[tauri::command]
pub async fn item_entities(state: State<'_, AppState>, item_id: i64) -> AppResult<Vec<Entity>> {
    catalog::item_entities(&state.conn()?, item_id)
}

/// 编辑时的输入提示
#[tauri::command]
pub async fn suggest_entities(
    state: State<'_, AppState>,
    scope: String,
    kind: String,
    query: String,
    limit: u32,
) -> AppResult<Vec<Entity>> {
    catalog::suggest_entities(&state.conn()?, &scope, &kind, &query, limit.min(50) as usize)
}

#[tauri::command]
pub async fn create_entity(state: State<'_, AppState>, scope: String, kind: String, names: Vec<NameInput>) -> AppResult<Entity> {
    let conn = state.conn()?;
    let id = catalog::create_entity(&conn, &scope, &kind, names)?;
    catalog::get_entity(&conn, id)
}

#[tauri::command]
pub async fn save_entity_names(state: State<'_, AppState>, id: i64, names: Vec<NameInput>) -> AppResult<Entity> {
    let conn = state.conn()?;
    catalog::save_entity_names(&conn, id, names)?;
    catalog::get_entity(&conn, id)
}

/// 作品加上 / 拿掉一个标签（作者、系列……）
#[tauri::command]
pub async fn link_entity(state: State<'_, AppState>, item_id: i64, entity_id: i64, linked: bool) -> AppResult<()> {
    catalog::link(&state.conn()?, item_id, entity_id, linked)
}

#[tauri::command]
pub async fn merge_entities(state: State<'_, AppState>, target: i64, sources: Vec<i64>) -> AppResult<Entity> {
    let conn = state.conn()?;
    catalog::merge_entities(&conn, target, &sources)?;
    catalog::get_entity(&conn, target)
}

#[tauri::command]
pub async fn delete_entity(state: State<'_, AppState>, id: i64) -> AppResult<()> {
    catalog::delete_entity(&state.conn()?, id)
}

#[tauri::command]
pub async fn item_titles(state: State<'_, AppState>, item_id: i64) -> AppResult<Vec<Title>> {
    catalog::item_titles(&state.conn()?, item_id)
}

#[tauri::command]
pub async fn save_item_titles(state: State<'_, AppState>, item_id: i64, titles: Vec<Title>) -> AppResult<Vec<Title>> {
    let conn = state.conn()?;
    catalog::save_item_titles(&conn, item_id, titles)?;
    catalog::item_titles(&conn, item_id)
}

/// 补全罗马字：有日文名、罗马字是空的或自动生成的，全部重新生成
#[tauri::command]
pub async fn regen_romaji(state: State<'_, AppState>) -> AppResult<usize> {
    catalog::regen_romaji(&state.conn()?)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchItem {
    #[serde(flatten)]
    summary: ItemSummary,
    /// 为什么会搜到它
    reason: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResponse {
    entities: Vec<crate::search::EntityHit>,
    items: Vec<SearchItem>,
}

#[tauri::command]
pub async fn search(state: State<'_, AppState>, query: String, kind: String, limit: u32) -> AppResult<SearchResponse> {
    let mounts = state.mounts();
    let conn = state.conn()?;
    let sel = item_select(&conn);
    let found = crate::search::search(&conn, &query, &kind, limit.clamp(1, 1000) as usize)?;
    // 一次查出全部作品的摘要，再照搜索结果的顺序排回去
    let ids: Vec<i64> = found.items.iter().map(|h| h.id).collect();
    let mut stmt = conn.prepare(&format!("{sel} WHERE i.hidden = 0 AND i.missing_since IS NULL AND i.id IN (SELECT value FROM json_each(?1))"))?;
    let mut by_id: HashMap<i64, ItemSummary> = stmt
        .query_map([serde_json::to_string(&ids).unwrap_or_default()], |r| summary_from_row(r, &mounts))?
        .map(|s| s.map(|s| (s.id, s)))
        .collect::<Result<_, _>>()?;
    let items = found
        .items
        .into_iter()
        .filter_map(|h| by_id.remove(&h.id).map(|summary| SearchItem { summary, reason: h.reason }))
        .collect();
    Ok(SearchResponse { entities: found.entities, items })
}

/// 从文件夹名生成标签（见 folder_tags.rs）
#[tauri::command]
pub async fn import_folder_tags(state: State<'_, AppState>, dir_id: i64) -> AppResult<crate::folder_tags::FolderTagResult> {
    crate::folder_tags::import(&state.conn()?, dir_id)
}

// ============================== M5：筛选、收藏夹、批量编辑 ==============================

use crate::batch::{self, BatchOp, BatchResult};
use crate::collections::{self, CollectionInfo, OrderKey};
use crate::filter::{self, FilterQuery};

/// 一批标签（筛选页显示条件用）
#[tauri::command]
pub async fn get_entities(state: State<'_, AppState>, ids: Vec<i64>) -> AppResult<Vec<Entity>> {
    let conn = state.conn()?;
    ids.into_iter().filter_map(|id| catalog::get_entity(&conn, id).ok()).map(Ok).collect()
}

/// 多条件筛选，一页一页拿
#[tauri::command]
pub async fn filter_items(
    state: State<'_, AppState>,
    query: FilterQuery,
    sort: String,
    page: u32,
    page_size: u32,
) -> AppResult<ItemPage> {
    let mounts = state.mounts();
    let conn = state.conn()?;
    let sel = item_select(&conn);
    let (where_sql, mut args) = filter::where_sql(&conn, &query)?;
    let total = filter::count(&conn, &query)?;
    let page_size = page_size.clamp(1, 500) as i64;
    args.push(rusqlite::types::Value::Integer(page_size));
    args.push(rusqlite::types::Value::Integer(page.saturating_sub(1) as i64 * page_size));
    let mut stmt = conn.prepare(&format!("{sel} WHERE {where_sql} ORDER BY {} LIMIT ? OFFSET ?", sort_sql(&sort)))?;
    let items = stmt
        .query_map(rusqlite::params_from_iter(args), |r| summary_from_row(r, &mounts))?
        .collect::<Result<_, _>>()?;
    Ok(ItemPage { items, total })
}

#[tauri::command]
pub async fn list_collections(state: State<'_, AppState>, kind: String) -> AppResult<Vec<CollectionInfo>> {
    collections::list(&state.conn()?, &kind)
}

#[tauri::command]
pub async fn create_collection(state: State<'_, AppState>, kind: String, name: String) -> AppResult<i64> {
    collections::create(&state.conn()?, &kind, &name)
}

#[tauri::command]
pub async fn create_smart_collection(state: State<'_, AppState>, name: String, query: FilterQuery) -> AppResult<i64> {
    collections::create_smart(&state.conn()?, &name, &query)
}

#[tauri::command]
pub async fn update_smart_collection(state: State<'_, AppState>, id: i64, query: FilterQuery) -> AppResult<()> {
    collections::update_smart(&state.conn()?, id, &query)
}

#[tauri::command]
pub async fn rename_collection(state: State<'_, AppState>, id: i64, smart: bool, name: String) -> AppResult<()> {
    collections::rename(&state.conn()?, id, smart, &name)
}

#[tauri::command]
pub async fn delete_collection(state: State<'_, AppState>, id: i64, smart: bool) -> AppResult<()> {
    collections::delete(&state.conn()?, id, smart)
}

#[tauri::command]
pub async fn reorder_collections(state: State<'_, AppState>, order: Vec<OrderKey>) -> AppResult<()> {
    collections::reorder(&state.conn()?, &order)
}

/// 一部作品在哪些收藏夹里（「加入收藏夹」窗口打勾用）
#[tauri::command]
pub async fn item_collections(state: State<'_, AppState>, item_id: i64) -> AppResult<Vec<i64>> {
    collections::of_item(&state.conn()?, item_id)
}

/// 一部作品加入 / 拿出一个收藏夹
#[tauri::command]
pub async fn set_item_collection(state: State<'_, AppState>, item_id: i64, collection_id: i64, member: bool) -> AppResult<()> {
    let conn = state.conn()?;
    if member {
        collections::add_items(&conn, &[collection_id], &[item_id])?;
    } else {
        collections::remove_items(&conn, collection_id, &[item_id])?;
    }
    Ok(())
}

/// 普通收藏夹里的作品（最新加进去的在前，或照排序）
#[tauri::command]
pub async fn collection_items(
    state: State<'_, AppState>,
    id: i64,
    sort: String,
    page: u32,
    page_size: u32,
) -> AppResult<ItemPage> {
    let mounts = state.mounts();
    let conn = state.conn()?;
    let sel = item_select(&conn);
    let total: i64 = conn.query_row(
        "SELECT COUNT(*) FROM collection_item ci JOIN item i ON i.id = ci.item_id WHERE ci.collection_id = ?1 AND i.hidden = 0 AND i.missing_since IS NULL",
        [id],
        |r| r.get(0),
    )?;
    let order = if sort == "collection" {
        "(SELECT position FROM collection_item WHERE collection_id = ?1 AND item_id = i.id) DESC"
    } else {
        sort_sql(&sort)
    };
    let page_size = page_size.clamp(1, 500) as i64;
    let mut stmt = conn.prepare(&format!(
        "{sel} WHERE i.hidden = 0 AND i.missing_since IS NULL AND i.id IN (SELECT item_id FROM collection_item WHERE collection_id = ?1)
         ORDER BY {order} LIMIT ?2 OFFSET ?3"
    ))?;
    let items = stmt
        .query_map((id, page_size, page.saturating_sub(1) as i64 * page_size), |r| summary_from_row(r, &mounts))?
        .collect::<Result<_, _>>()?;
    Ok(ItemPage { items, total })
}

#[tauri::command]
pub async fn remove_from_collection(state: State<'_, AppState>, collection_id: i64, item_ids: Vec<i64>) -> AppResult<()> {
    collections::remove_items(&state.conn()?, collection_id, &item_ids)
}

/// 收藏夹里随机挑一部
#[tauri::command]
pub async fn random_collection_item(state: State<'_, AppState>, id: i64, smart: bool) -> AppResult<Option<i64>> {
    collections::random_item(&state.conn()?, id, smart)
}

/// 批量编辑（多选后做一件事），可以用 undo_batch 撤销
#[tauri::command]
pub async fn batch_apply(state: State<'_, AppState>, item_ids: Vec<i64>, op: BatchOp) -> AppResult<BatchResult> {
    batch::apply(&state.conn()?, &item_ids, op)
}

/// 撤销上一次批量操作；没有可以撤销的回传 None
#[tauri::command]
pub async fn undo_batch(state: State<'_, AppState>) -> AppResult<Option<String>> {
    batch::undo(&state.conn()?)
}

/// 现在有没有可以撤销的批量操作
#[tauri::command]
pub async fn pending_undo(state: State<'_, AppState>) -> AppResult<Option<String>> {
    Ok(batch::pending(&state.conn()?))
}

// ============================== M6：来源、按编号抓取资料 ==============================

use crate::fetch::{self, ApplyInput, Proposal};
use crate::sources::{self, SourceInfo};

#[tauri::command]
pub async fn list_sources(state: State<'_, AppState>, item_id: i64) -> AppResult<Vec<SourceInfo>> {
    sources::list(&state.conn()?, item_id)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddSourceResult {
    sources: Vec<SourceInfo>,
    /// 同网站同编号的其他作品（可能重复）
    duplicates: Vec<ItemSummary>,
}

/// 加来源：贴网址或编号，自动认出网站
#[tauri::command]
pub async fn add_source(state: State<'_, AppState>, item_id: i64, text: String) -> AppResult<AddSourceResult> {
    let mounts = state.mounts();
    let conn = state.conn()?;
    let kind: String = conn.query_row("SELECT kind FROM item WHERE id = ?1", [item_id], |r| r.get(0))?;
    let parsed = sources::parse(&text, &kind).ok_or_else(|| {
        msg("认不出来：nhentai 贴网址或编号（123456），包子漫画贴网址，视频贴番号（ABC-123）或网址")
    })?;
    let (_, dup_ids) = sources::add(&conn, item_id, &parsed)?;
    let sel = item_select(&conn);
    let mut duplicates = Vec::new();
    for id in dup_ids {
        if let Ok(s) = conn.query_row(&format!("{sel} WHERE i.id = ?1"), [id], |r| summary_from_row(r, &mounts)) {
            duplicates.push(s);
        }
    }
    Ok(AddSourceResult { sources: sources::list(&conn, item_id)?, duplicates })
}

#[tauri::command]
pub async fn remove_source(state: State<'_, AppState>, id: i64) -> AppResult<()> {
    sources::remove(&state.conn()?, id)
}

/// 按编号抓一部，回传「现在 vs 抓到的」建议（会等到离上一次请求够久，所以可能要几秒）
#[tauri::command]
pub async fn fetch_proposal(state: State<'_, AppState>, item_id: i64) -> AppResult<Proposal> {
    let conn = state.conn()?;
    let id = sources::nhentai_id(&conn, item_id)?.ok_or_else(|| msg("这部作品没有 nhentai 编号，先在「来源」加一个"))?;
    let prefs = fetch::prefs(&conn);
    let gallery = fetch::fetch_nhentai(&id, prefs.interval).inspect_err(|e| {
        let _ = sources::mark_fetch(&conn, item_id, Err(&e.to_string()));
    })?;
    fetch::propose(&conn, item_id, &gallery, &prefs)
}

/// 套用使用者在对比画面勾的项目
#[tauri::command]
pub async fn apply_fetch(state: State<'_, AppState>, item_id: i64, input: ApplyInput) -> AppResult<usize> {
    let conn = state.conn()?;
    let changed = fetch::apply(&conn, item_id, input)?;
    sources::mark_fetch(&conn, item_id, Ok(()))?;
    Ok(changed)
}

/// 几部作品的抓取状态（首页「还没抓到资料的」写原因用）
#[tauri::command]
pub async fn fetch_status(state: State<'_, AppState>, item_ids: Vec<i64>) -> AppResult<Vec<sources::FetchStatus>> {
    sources::fetch_status(&state.conn()?, &item_ids)
}

/// 批量抓取的进度（事件 `fetch://progress`）
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FetchProgress {
    pub done: usize,
    pub total: usize,
    pub current: String,
    pub ok: usize,
    pub failed: usize,
    /// 没有 nhentai 编号、跳过的
    pub no_id: usize,
    pub running: bool,
    pub message: Option<String>,
    /// 这一批抓到的全部 tag（结束时才有）：给使用者挑哪些以后不要
    pub tags: Vec<TagSeen>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TagSeen {
    pub name: String,
    pub count: usize,
    pub zh: Option<String>,
    pub skipped: bool,
}

/// 批量抓取：在背景一部一部抓，只补空的（不覆盖、跳过清单不要），进度用事件送出
#[tauri::command]
pub async fn fetch_batch(app: AppHandle, state: State<'_, AppState>, item_ids: Vec<i64>) -> AppResult<()> {
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut job = state.fetch_job.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if job.is_some() {
            return Err(msg("已经在批量抓取了，等它做完或取消"));
        }
        *job = Some(Arc::clone(&cancel));
    }
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        let mut p = FetchProgress { total: item_ids.len(), running: true, ..Default::default() };
        let mut seen: HashMap<String, (usize, bool)> = HashMap::new();
        let result = (|| -> AppResult<()> {
            let conn = state.conn()?;
            let prefs = fetch::prefs(&conn);
            let skip: Vec<String> = prefs.skip_tags.iter().map(|s| crate::names::norm(s)).collect();
            for &item_id in &item_ids {
                if cancel.load(Ordering::Relaxed) {
                    p.message = Some("已取消".into());
                    break;
                }
                let name: String = conn.query_row("SELECT name FROM item WHERE id = ?1", [item_id], |r| r.get(0)).unwrap_or_default();
                p.current = name;
                let _ = app.emit("fetch://progress", &p);
                match sources::nhentai_id(&conn, item_id)? {
                    None => p.no_id += 1,
                    Some(id) => match fetch_with_retry(&id, prefs.interval, &cancel, |wait| {
                        p.message = Some(format!("#{id}：nhentai 说请求太多（429），等 {wait} 秒再试"));
                        let _ = app.emit("fetch://progress", &p);
                    })
                    .and_then(|g| {
                            for (t, n) in &g.tags {
                                if t == "tag" {
                                    seen.entry(n.clone()).or_insert((0, skip.contains(&crate::names::norm(n)))).0 += 1;
                                }
                            }
                            fetch::propose(&conn, item_id, &g, &prefs)
                        })
                        .and_then(|proposal| fetch::auto_apply(&conn, &proposal))
                    {
                        Ok(_) => {
                            p.ok += 1;
                            sources::mark_fetch(&conn, item_id, Ok(()))?;
                        }
                        Err(e) => {
                            p.failed += 1;
                            p.message = Some(format!("#{id}：{e}"));
                            sources::mark_fetch(&conn, item_id, Err(&e.to_string()))?;
                        }
                    },
                }
                p.done += 1;
                let _ = app.emit("fetch://progress", &p);
            }
            Ok(())
        })();
        if let Err(e) = result {
            p.message = Some(e.to_string());
        }
        let mut tags: Vec<TagSeen> = seen
            .into_iter()
            .map(|(name, (count, skipped))| TagSeen { zh: fetch::tag_zh(&name).map(str::to_owned), name, count, skipped })
            .collect();
        tags.sort_by(|a, b| b.count.cmp(&a.count).then(a.name.cmp(&b.name)));
        p.tags = tags;
        p.running = false;
        p.current.clear();
        let _ = app.emit("fetch://progress", &p);
        *state.fetch_job.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    });
    Ok(())
}

/// 抓一部；nhentai 回 429（请求太多）就等一分钟再试一次（等的时候也看取消旗标）
fn fetch_with_retry(id: &str, interval: f64, cancel: &AtomicBool, on_wait: impl FnOnce(u64)) -> AppResult<fetch::Gallery> {
    match fetch::fetch_nhentai(id, interval) {
        Err(e) if e.to_string().contains("429") => {
            const WAIT_S: u64 = 60;
            on_wait(WAIT_S);
            for _ in 0..WAIT_S {
                if cancel.load(Ordering::Relaxed) {
                    return Err(e);
                }
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
            fetch::fetch_nhentai(id, interval)
        }
        other => other,
    }
}

#[tauri::command]
pub async fn cancel_fetch_batch(state: State<'_, AppState>) -> AppResult<()> {
    if let Some(flag) = state.fetch_job.lock().unwrap_or_else(std::sync::PoisonError::into_inner).as_ref() {
        flag.store(true, Ordering::Relaxed);
    }
    Ok(())
}

/// 资料抓取的设置（跳过清单的预设值也在这里，设置页显示用）
#[tauri::command]
pub async fn get_fetch_prefs(state: State<'_, AppState>) -> AppResult<fetch::FetchPrefs> {
    Ok(fetch::prefs(&state.conn()?))
}

/// 用系统的浏览器打开网址（来源的「打开网页」）。只收 http / https，不让网页借这个打开本机文件或程序
#[tauri::command]
pub async fn open_url(url: String) -> AppResult<()> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err(msg("只能打开 http / https 网址"));
    }
    // explorer 会交给默认浏览器；网址整个当一个参数，不经过命令行解析
    std::process::Command::new("explorer").arg(&url).spawn()?;
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeSuggestion {
    keep: Entity,
    merge: Entity,
    shared: usize,
}

/// 标签页的「可能是同一个」（见 catalog::merge_suggestions）
#[tauri::command]
pub async fn merge_suggestions(state: State<'_, AppState>, scope: String) -> AppResult<Vec<MergeSuggestion>> {
    Ok(catalog::merge_suggestions(&state.conn()?, &scope)?
        .into_iter()
        .map(|(keep, merge, shared)| MergeSuggestion { keep, merge, shared })
        .collect())
}

// ---------------------------------------------------------------- 已移除的作品

/// 作品摘要 + 在哪里（设置页「已移除的作品」用）
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HiddenItem {
    #[serde(flatten)]
    summary: ItemSummary,
    location: String,
}

/// 设置页「已移除的作品」：列出 `kind` 的全部已移除作品
#[tauri::command]
pub async fn list_hidden_items(state: State<'_, AppState>, kind: String) -> AppResult<Vec<HiddenItem>> {
    let mounts = state.mounts();
    let conn = state.conn()?;
    let sel = item_select(&conn);
    let mut stmt = conn.prepare(&format!("{sel} WHERE i.hidden = 1 AND i.kind = ?1 ORDER BY title COLLATE NOCASE"))?;
    let summaries = stmt.query_map([&kind], |r| summary_from_row(r, &mounts))?.collect::<Result<Vec<_>, _>>()?;
    let mut loc = conn.prepare("SELECT v.label || ' : /' || i.rel_path FROM item i JOIN volume v ON v.id = i.volume_id WHERE i.id = ?1")?;
    summaries
        .into_iter()
        .map(|summary| {
            let location = loc.query_row([summary.id], |r| r.get(0))?;
            Ok(HiddenItem { summary, location })
        })
        .collect()
}

/// 把已移除的作品放回库里；回传恢复了几部
#[tauri::command]
pub async fn unhide_items(state: State<'_, AppState>, ids: Vec<i64>) -> AppResult<usize> {
    let mut conn = state.conn()?;
    let tx = conn.transaction()?;
    let mut n = 0;
    for id in ids {
        n += tx.execute("UPDATE item SET hidden = 0 WHERE id = ?1 AND hidden = 1", [id])?;
    }
    tx.commit()?;
    Ok(n)
}
