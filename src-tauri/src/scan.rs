//! 扫描一个媒体库目录：找出作品 → 算指纹、读信息、做缩略图 → 写进数据库。
//!
//! 三种线程分工（这就是交接说明里说的「跨线程传数据」）：
//!
//! ```text
//!  扫描线程（run）            rayon 线程池（3 个）            扫描线程（run）
//!  ─────────────────        ──────────────────────        ──────────────────
//!  1. 走目录树找候选   ──►   2. 每个候选：指纹、ffprobe、   ──►  3. 从 channel 收结果，
//!     跳过没变的              缩略图（慢，并行做）               分批写数据库、发进度事件
//!                                   │  mpsc::channel  │
//! ```
//!
//! - 只有扫描线程写数据库，线程池只做「读文件、算东西」，不碰数据库 → 不用加锁。
//! - 线程池只开 3 个：HDD 是机械臂，开太多线程反而互相抢着寻道变慢。
//! - 取消：每个任务开始前看一眼 `cancel` 旗标。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use rayon::prelude::*;
use serde::Serialize;
use walkdir::WalkDir;

use crate::error::{now_s, AppResult};
use crate::media::{self, VideoProbe};
use crate::pages::{ext_of, is_image, MangaSource, ARCHIVE_EXTS};
use crate::state::AppPaths;
use crate::tools::Tools;
use crate::fingerprint;

pub const VIDEO_EXTS: &[&str] = &["mp4", "m4v", "mkv", "webm", "mov", "avi", "wmv", "flv", "ts", "m2ts"];

/// 发给前端的进度（事件名 `scan://progress`）
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanProgress {
    pub dir_id: i64,
    /// discover（找文件中）/ process（处理中）/ done / cancelled / error
    pub phase: &'static str,
    pub done: usize,
    pub total: usize,
    pub current: String,
    pub added: usize,
    pub updated: usize,
    pub skipped: usize,
    pub failed: usize,
    pub message: Option<String>,
}

/// 走目录树找到的一个作品候选
enum Candidate {
    Video { rel: String, path: PathBuf, size: u64 },
    Archive { rel: String, path: PathBuf, size: u64 },
    /// 直接放着图片的文件夹 = 一部漫画；pages 已经按自然排序排好
    Folder { rel: String, path: PathBuf, pages: Vec<(PathBuf, u64)> },
}

impl Candidate {
    fn rel(&self) -> &str {
        match self {
            Self::Video { rel, .. } | Self::Archive { rel, .. } | Self::Folder { rel, .. } => rel,
        }
    }
    fn size(&self) -> u64 {
        match self {
            Self::Video { size, .. } | Self::Archive { size, .. } => *size,
            Self::Folder { pages, .. } => pages.iter().map(|(_, s)| s).sum(),
        }
    }
}

/// 线程池处理完一个候选的结果
struct Processed {
    rel: String,
    format: String,
    size: u64,
    fingerprint: String,
    title: String,
    has_thumb: bool,
    page_count: Option<usize>,
    video: Option<VideoProbe>,
}

/// 扫描的入口。在自己的线程里跑（`commands.rs` 负责开线程），跑完才返回。
///
/// 进度通过 `report` 回调送出去：在软件里它会发 Tauri 事件，在 `examples/scan_dir.rs`
/// 里只是印出来。扫描本身因此不依赖 Tauri，可以单独测试。
#[allow(clippy::too_many_arguments)]
pub fn run(
    paths: &AppPaths,
    tools: &Tools,
    dir_id: i64,
    root: &Path,
    kind: &str,
    cancel: &Arc<AtomicBool>,
    report: &dyn Fn(&ScanProgress),
) -> ScanProgress {
    let mut progress = ScanProgress {
        dir_id,
        phase: "discover",
        done: 0,
        total: 0,
        current: String::new(),
        added: 0,
        updated: 0,
        skipped: 0,
        failed: 0,
        message: None,
    };
    match scan(paths, tools, dir_id, root, kind, cancel, &mut progress, report) {
        Ok(()) => progress.phase = if cancel.load(Ordering::Relaxed) { "cancelled" } else { "done" },
        Err(e) => {
            progress.phase = "error";
            progress.message = Some(e.to_string());
        }
    }
    progress.current.clear();
    report(&progress);
    progress
}

#[allow(clippy::too_many_arguments)]
fn scan(
    paths: &AppPaths,
    tools: &Tools,
    dir_id: i64,
    root: &Path,
    kind: &str,
    cancel: &Arc<AtomicBool>,
    progress: &mut ScanProgress,
    report: &dyn Fn(&ScanProgress),
) -> AppResult<()> {
    if !root.is_dir() {
        return Err(crate::error::msg(format!("找不到文件夹 {}（硬盘没接上？）", root.display())));
    }
    report(progress);

    // ---- 1. 找候选 ----
    let candidates = discover(root, kind);
    let mut conn = crate::db::open(&paths.db_file)?;

    // 已经在库里、大小也没变的跳过（增量扫描；M1 再加「文件不见了 / 搬家了」的处理）
    let known: HashMap<String, (i64, bool)> = {
        let mut stmt = conn.prepare("SELECT rel_path, size, has_thumb FROM item WHERE dir_id = ?1")?;
        let rows = stmt.query_map([dir_id], |r| Ok((r.get::<_, String>(0)?, (r.get::<_, i64>(1)?, r.get::<_, bool>(2)?))))?;
        rows.collect::<Result<_, _>>()?
    };
    let todo: Vec<Candidate> = candidates
        .into_iter()
        .filter(|c| match known.get(c.rel()) {
            Some((size, has_thumb)) if *size as u64 == c.size() && *has_thumb => {
                progress.skipped += 1;
                false
            }
            _ => true,
        })
        .collect();
    progress.phase = "process";
    progress.total = todo.len();
    report(progress);

    // ---- 2. 交给线程池处理，结果从 channel 送回来 ----
    let (tx, rx) = mpsc::channel::<Result<Processed, (String, String)>>();
    let pool = rayon::ThreadPoolBuilder::new().num_threads(3).build().map_err(|e| crate::error::msg(e.to_string()))?;
    let thumbs_dir = paths.thumbs_dir.clone();
    let tools = tools.clone();
    // Arc = 多个线程共用同一个旗标；clone 只是多一个指向它的「把手」，不是复制一份
    let worker_cancel = Arc::clone(cancel);
    let worker = std::thread::spawn(move || {
        pool.install(|| {
            todo.into_par_iter().for_each_with(tx, |tx, candidate| {
                if worker_cancel.load(Ordering::Relaxed) {
                    return;
                }
                let rel = candidate.rel().to_owned();
                let result = process(candidate, &tools, &thumbs_dir).map_err(|e| (rel, e.to_string()));
                // 送不出去 = 接收端已经不在了（扫描出错结束），直接丢掉
                let _ = tx.send(result);
            });
        });
        // for_each_with 结束时所有 tx 的复本都被丢掉，rx 那边的 for 循环就会结束
    });

    // ---- 3. 收结果、写数据库 ----
    let mut batch: Vec<Processed> = Vec::new();
    let mut last_emit = Instant::now();
    for result in rx {
        progress.done += 1;
        match result {
            Ok(item) => {
                progress.current = item.rel.clone();
                if known.contains_key(&item.rel) { progress.updated += 1 } else { progress.added += 1 }
                batch.push(item);
            }
            Err((rel, err)) => {
                progress.failed += 1;
                progress.current = format!("{rel}：{err}");
            }
        }
        // 一笔一个交易太慢，攒 50 笔写一次
        if batch.len() >= 50 {
            write_batch(&mut conn, dir_id, kind, &mut batch)?;
        }
        // 进度最多每 100 毫秒发一次，界面不用一秒重画几百次
        if last_emit.elapsed() > Duration::from_millis(100) {
            report(progress);
            last_emit = Instant::now();
        }
    }
    let _ = worker.join();
    write_batch(&mut conn, dir_id, kind, &mut batch)?;
    conn.execute("UPDATE library_dir SET last_scan_at = ?1 WHERE id = ?2", (now_s(), dir_id))?;
    Ok(())
}

/// 走目录树找候选。漫画：直接放着图片的文件夹、zip / cbz；视频：视频文件。
fn discover(root: &Path, kind: &str) -> Vec<Candidate> {
    let mut out = Vec::new();
    let mut image_dirs: HashMap<PathBuf, Vec<(PathBuf, u64)>> = HashMap::new();
    let walker = WalkDir::new(root).follow_links(false).into_iter().filter_entry(|e| !is_skipped(e.file_name()));
    for entry in walker.flatten() {
        if !entry.file_type().is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy();
        let ext = ext_of(&name);
        // Windows 上 walkdir 的 metadata 是列目录时顺便拿到的，不用再去读硬盘
        let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
        let path = entry.path().to_path_buf();
        if kind == "manga" {
            if is_image(&name) {
                if let Some(parent) = path.parent() {
                    image_dirs.entry(parent.to_path_buf()).or_default().push((path, size));
                }
            } else if ARCHIVE_EXTS.contains(&ext.as_str()) {
                out.push(Candidate::Archive { rel: rel_of(root, &path), path, size });
            }
        } else if VIDEO_EXTS.contains(&ext.as_str()) {
            out.push(Candidate::Video { rel: rel_of(root, &path), path, size });
        }
    }
    for (dir, mut pages) in image_dirs {
        pages.sort_by(|a, b| {
            let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            crate::pages::natural_cmp(&name(&a.0), &name(&b.0))
        });
        out.push(Candidate::Folder { rel: rel_of(root, &dir), path: dir, pages });
    }
    out.sort_by(|a, b| crate::pages::natural_cmp(a.rel(), b.rel()));
    out
}

/// 系统文件夹和隐藏文件夹不扫
fn is_skipped(name: &std::ffi::OsStr) -> bool {
    let name = name.to_string_lossy();
    name.starts_with('$') || name.starts_with('.') || name == "System Volume Information" || name == "__MACOSX"
}

/// 相对路径，统一用 `/` 分隔（以后放到 NAS 上也一样）
fn rel_of(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .map(|p| p.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/"))
        .unwrap_or_default()
}

fn title_of(path: &Path, is_file: bool) -> String {
    let name = if is_file { path.file_stem() } else { path.file_name() };
    name.map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// 处理一个候选（在线程池里跑）：指纹、信息、缩略图
fn process(candidate: Candidate, tools: &Tools, thumbs_dir: &Path) -> AppResult<Processed> {
    match candidate {
        Candidate::Folder { rel, path, pages } => {
            let (fingerprint, size) = fingerprint::of_folder(&pages)?;
            let thumb = media::thumb_path(thumbs_dir, &fingerprint);
            let has_thumb = thumb.is_file()
                || pages.first().is_some_and(|(first, _)| {
                    std::fs::read(first).ok().is_some_and(|bytes| media::make_manga_thumb(&bytes, &thumb).is_ok())
                });
            Ok(Processed {
                title: title_of(&path, false),
                rel,
                format: "folder".into(),
                size,
                fingerprint,
                has_thumb,
                page_count: Some(pages.len()),
                video: None,
            })
        }
        Candidate::Archive { rel, path, .. } => {
            let (fingerprint, size) = fingerprint::of_file(&path)?;
            let format = ext_of(&path.to_string_lossy());
            let source = MangaSource::new(path.clone(), &format);
            let page_count = source.list_pages()?.len();
            let thumb = media::thumb_path(thumbs_dir, &fingerprint);
            let has_thumb = thumb.is_file()
                || (page_count > 0
                    && source.read_page(0).ok().is_some_and(|(bytes, _)| media::make_manga_thumb(&bytes, &thumb).is_ok()));
            Ok(Processed {
                title: title_of(&path, true),
                rel,
                format,
                size,
                fingerprint,
                has_thumb,
                page_count: Some(page_count),
                video: None,
            })
        }
        Candidate::Video { rel, path, .. } => {
            let (fingerprint, size) = fingerprint::of_file(&path)?;
            let probe = match &tools.ffprobe {
                Some(ffprobe) => media::probe_video(ffprobe, &path).unwrap_or_default(),
                None => VideoProbe::default(),
            };
            let thumb = media::thumb_path(thumbs_dir, &fingerprint);
            let has_thumb = thumb.is_file()
                || tools.ffmpeg.as_ref().is_some_and(|ffmpeg| {
                    // 截在 10% 的地方（片头常是黑画面），太短的视频就截第 1 秒
                    let at = probe.duration_s.map(|d| (d * 0.1).max(1.0).min(d / 2.0)).unwrap_or(3.0);
                    media::grab_frame(ffmpeg, &path, at, &thumb).is_ok() || media::grab_frame(ffmpeg, &path, 0.0, &thumb).is_ok()
                });
            Ok(Processed {
                title: title_of(&path, true),
                rel,
                format: ext_of(&path.to_string_lossy()),
                size,
                fingerprint,
                has_thumb,
                page_count: None,
                video: Some(probe),
            })
        }
    }
}

/// 把攒着的一批结果写进数据库（一个交易）
fn write_batch(conn: &mut rusqlite::Connection, dir_id: i64, kind: &str, batch: &mut Vec<Processed>) -> AppResult<()> {
    if batch.is_empty() {
        return Ok(());
    }
    let tx = conn.transaction()?;
    {
        // 同一个目录、同一个相对路径已经有了就更新（保留阅读进度、打开次数等）
        let mut upsert_item = tx.prepare(
            "INSERT INTO item (kind, dir_id, rel_path, format, size, fingerprint, title, has_thumb, added_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT (dir_id, rel_path) DO UPDATE SET
                 format = excluded.format, size = excluded.size,
                 fingerprint = excluded.fingerprint, has_thumb = excluded.has_thumb
             RETURNING id",
        )?;
        let mut upsert_manga = tx.prepare(
            "INSERT INTO item_manga (item_id, page_count) VALUES (?1, ?2)
             ON CONFLICT (item_id) DO UPDATE SET page_count = excluded.page_count",
        )?;
        let mut upsert_video = tx.prepare(
            "INSERT INTO item_video (item_id, duration_s, width, height, codec, playable_inline)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (item_id) DO UPDATE SET duration_s = excluded.duration_s, width = excluded.width,
                 height = excluded.height, codec = excluded.codec, playable_inline = excluded.playable_inline",
        )?;
        let now = now_s();
        for item in batch.drain(..) {
            let id: i64 = upsert_item.query_row(
                (kind, dir_id, &item.rel, &item.format, item.size as i64, &item.fingerprint, &item.title, item.has_thumb, now),
                |r| r.get(0),
            )?;
            if let Some(pages) = item.page_count {
                upsert_manga.execute((id, pages as i64))?;
            }
            if let Some(v) = item.video {
                let playable = media::playable_inline(&item.format, v.codec.as_deref());
                upsert_video.execute((id, v.duration_s, v.width, v.height, &v.codec, playable))?;
            }
        }
    }
    tx.commit()?;
    Ok(())
}
