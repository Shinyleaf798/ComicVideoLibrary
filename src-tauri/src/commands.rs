//! 前端能调用的指令（`#[tauri::command]`）。前端只通过 `src/api.ts` 调用这些。
//!
//! 全部写成 `async`：Tauri 2 的同步指令跑在主线程上，问一个断线的 NAS 或开一个对话框
//! 就会让整个窗口卡住；async 指令跑在背景的线程池里。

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
         LEFT JOIN item i ON i.volume_id = d.volume_id AND i.kind = d.kind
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
            item_count: r.get(7)?,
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
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemPage {
    items: Vec<ItemSummary>,
    total: i64,
}

/// 共用的 SELECT：作品 + 漫画 / 视频专属字段 + 所在硬盘。
/// 标题：有中文标题先用中文，没有就用文件名（四语言和显示顺序在 M4 做）
const ITEM_SELECT: &str = "
    SELECT i.id, i.kind, COALESCE((SELECT t.value FROM item_title t WHERE t.item_id = i.id AND t.lang = 'zh'), i.name) AS title,
           i.format, i.has_thumb, i.volume_id, i.missing_since IS NOT NULL, v.label,
           m.page_count, m.read_page, vi.duration_s, vi.width, vi.height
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
        "title" => "title COLLATE NOCASE, i.id",
        "opened" => "i.open_count DESC, i.last_opened_at DESC, i.id DESC",
        _ => "i.added_at DESC, i.id DESC",
    };
    let page_size = page_size.clamp(1, 500) as i64;
    let offset = page.saturating_sub(1) as i64 * page_size;
    let mounts = state.mounts();
    let conn = state.conn()?;
    let total: i64 = conn.query_row("SELECT COUNT(*) FROM item WHERE kind = ?1", [&kind], |r| r.get(0))?;
    let mut stmt = conn.prepare(&format!("{ITEM_SELECT} WHERE i.kind = ?1 ORDER BY {order} LIMIT ?2 OFFSET ?3"))?;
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
    codec: Option<String>,
    playable_inline: Option<bool>,
    added_at: i64,
    open_count: i64,
}

#[tauri::command]
pub async fn get_item(state: State<'_, AppState>, id: i64) -> AppResult<ItemDetail> {
    let mounts = state.mounts();
    let conn = state.conn()?;
    // 先拿和列表一样的那些字段……
    let summary = conn
        .query_row(&format!("{ITEM_SELECT} WHERE i.id = ?1"), [id], |r| summary_from_row(r, &mounts))
        .map_err(|_| msg("找不到这个作品"))?;
    // ……再拿详情页才要的
    conn.query_row(
        "SELECT i.volume_id, v.last_mount_path, i.rel_path, i.size, i.fingerprint, i.added_at, i.open_count,
                vi.codec, vi.playable_inline
         FROM item i JOIN volume v ON v.id = i.volume_id LEFT JOIN item_video vi ON vi.item_id = i.id WHERE i.id = ?1",
        [id],
        |r| {
            let root = mounts.get(&r.get::<_, i64>(0)?).cloned().unwrap_or_else(|| PathBuf::from(r.get::<_, String>(1).unwrap_or_default()));
            Ok(ItemDetail {
                summary,
                path: volume::join(&root, &r.get::<_, String>(2)?).to_string_lossy().into_owned(),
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
