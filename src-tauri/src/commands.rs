//! 前端能调用的指令（`#[tauri::command]`）。前端只通过 `src/api.ts` 调用这些。
//!
//! 全部写成 `async`：Tauri 2 的同步指令跑在主线程上，查一个离线硬盘的路径
//! 或开一个对话框就会让整个窗口卡住；async 指令跑在背景的线程池里。

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;

use crate::error::{msg, now_s, AppError, AppResult};
use crate::scan;
use crate::state::{AppState, ScanJob};

// ============================== 媒体库目录与扫描 ==============================

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryDir {
    id: i64,
    path: String,
    kind: String,
    /// 文件夹现在找得到吗（硬盘有没有接上）
    online: bool,
    item_count: i64,
    last_scan_at: Option<i64>,
    /// 正在扫描的就是这个目录
    scanning: bool,
}

#[tauri::command]
pub async fn list_library_dirs(state: State<'_, AppState>) -> AppResult<Vec<LibraryDir>> {
    let scanning = state.scan_slot().as_ref().map(|j| j.dir_id);
    let conn = state.conn()?;
    let mut stmt = conn.prepare(
        "SELECT d.id, d.path, d.kind, d.last_scan_at, (SELECT COUNT(*) FROM item i WHERE i.dir_id = d.id)
         FROM library_dir d ORDER BY d.id",
    )?;
    let rows = stmt.query_map([], |r| {
        let path: String = r.get(1)?;
        let id: i64 = r.get(0)?;
        Ok(LibraryDir {
            id,
            online: PathBuf::from(&path).is_dir(),
            path,
            kind: r.get(2)?,
            last_scan_at: r.get(3)?,
            item_count: r.get(4)?,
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

/// 加一个目录并马上开始扫描。同一个路径加第二次就直接重新扫描。
#[tauri::command]
pub async fn add_library_dir(app: AppHandle, state: State<'_, AppState>, path: String, kind: String) -> AppResult<i64> {
    if kind != "manga" && kind != "video" {
        return Err(msg("类型只能是漫画或视频"));
    }
    if !PathBuf::from(&path).is_dir() {
        return Err(msg(format!("找不到文件夹 {path}")));
    }
    let conn = state.conn()?;
    conn.execute(
        "INSERT INTO library_dir (path, kind, added_at) VALUES (?1, ?2, ?3) ON CONFLICT (path) DO NOTHING",
        (&path, &kind, now_s()),
    )?;
    let id: i64 = conn.query_row("SELECT id FROM library_dir WHERE path = ?1", [&path], |r| r.get(0))?;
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
    let (path, kind): (String, String) = state
        .conn()?
        .query_row("SELECT path, kind FROM library_dir WHERE id = ?1", [dir_id], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(|_| msg("找不到这个目录"))?;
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
        scan::run(&state.paths, &state.tools, dir_id, &PathBuf::from(path), &kind, &cancel, &report);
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
    online: bool,
    page_count: Option<i64>,
    read_page: Option<i64>,
    duration_s: Option<f64>,
    width: Option<i64>,
    height: Option<i64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemPage {
    items: Vec<ItemSummary>,
    total: i64,
}

/// 共用的 SELECT：作品 + 漫画 / 视频专属字段 + 所在目录
const ITEM_SELECT: &str = "
    SELECT i.id, i.kind, i.title, i.format, i.has_thumb, d.path,
           m.page_count, m.read_page, v.duration_s, v.width, v.height
    FROM item i
    JOIN library_dir d ON d.id = i.dir_id
    LEFT JOIN item_manga m ON m.item_id = i.id
    LEFT JOIN item_video v ON v.item_id = i.id";

/// 目录在不在线：同一次查询里同一个目录只看一次硬盘
fn summary_from_row(r: &rusqlite::Row, online: &mut HashMap<String, bool>) -> rusqlite::Result<ItemSummary> {
    let dir: String = r.get(5)?;
    let is_online = *online.entry(dir.clone()).or_insert_with(|| PathBuf::from(&dir).is_dir());
    Ok(ItemSummary {
        id: r.get(0)?,
        kind: r.get(1)?,
        title: r.get(2)?,
        format: r.get(3)?,
        has_thumb: r.get(4)?,
        online: is_online,
        page_count: r.get(6)?,
        read_page: r.get(7)?,
        duration_s: r.get(8)?,
        width: r.get(9)?,
        height: r.get(10)?,
    })
}

#[tauri::command]
pub async fn list_items(
    state: State<'_, AppState>,
    kind: String,
    page: u32,
    page_size: u32,
    sort: String,
) -> AppResult<ItemPage> {
    // 排序只能是这几种之一，不把前端送来的字符串直接拼进 SQL
    let order = match sort.as_str() {
        "title" => "i.title COLLATE NOCASE, i.id",
        "opened" => "i.open_count DESC, i.last_opened_at DESC, i.id DESC",
        _ => "i.added_at DESC, i.id DESC",
    };
    let page_size = page_size.clamp(1, 500) as i64;
    let offset = page.saturating_sub(1) as i64 * page_size;
    let conn = state.conn()?;
    let total: i64 = conn.query_row("SELECT COUNT(*) FROM item WHERE kind = ?1", [&kind], |r| r.get(0))?;
    let mut stmt = conn.prepare(&format!("{ITEM_SELECT} WHERE i.kind = ?1 ORDER BY {order} LIMIT ?2 OFFSET ?3"))?;
    let mut online = HashMap::new();
    let items = stmt
        .query_map((&kind, page_size, offset), |r| summary_from_row(r, &mut online))?
        .collect::<Result<_, _>>()?;
    Ok(ItemPage { items, total })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemDetail {
    #[serde(flatten)]
    summary: ItemSummary,
    path: String,
    size: i64,
    fingerprint: String,
    codec: Option<String>,
    playable_inline: Option<bool>,
    added_at: i64,
    open_count: i64,
}

#[tauri::command]
pub async fn get_item(state: State<'_, AppState>, id: i64) -> AppResult<ItemDetail> {
    let conn = state.conn()?;
    let mut online = HashMap::new();
    // 先拿和列表一样的那些字段……
    let (summary, dir) = conn
        .query_row(&format!("{ITEM_SELECT} WHERE i.id = ?1"), [id], |r| {
            Ok((summary_from_row(r, &mut online)?, r.get::<_, String>(5)?))
        })
        .map_err(|_| msg("找不到这个作品"))?;
    // ……再拿详情页才要的
    conn.query_row(
        "SELECT i.rel_path, i.size, i.fingerprint, i.added_at, i.open_count, v.codec, v.playable_inline
         FROM item i LEFT JOIN item_video v ON v.item_id = i.id WHERE i.id = ?1",
        [id],
        |r| {
            let rel: String = r.get(0)?;
            let mut path = PathBuf::from(&dir);
            path.extend(rel.split('/').filter(|s| !s.is_empty()));
            Ok(ItemDetail {
                summary,
                path: path.to_string_lossy().into_owned(),
                size: r.get(1)?,
                fingerprint: r.get(2)?,
                added_at: r.get(3)?,
                open_count: r.get(4)?,
                codec: r.get(5)?,
                playable_inline: r.get(6)?,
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
    let detail = get_item(state, id).await?;
    let path = PathBuf::from(&detail.path);
    if !path.exists() {
        return Err(msg("文件不在线：硬盘没接上，或者文件被搬走了"));
    }
    let mut cmd = std::process::Command::new(mpv);
    if let Some(s) = start_s {
        cmd.arg(format!("--start={s:.1}"));
    }
    cmd.arg(path).spawn()?;
    Ok(())
}
