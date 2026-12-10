//! 扫描一个媒体库目录：找出作品 → 算指纹、读信息、做缩略图 → 写进数据库。
//!
//! ## 线程分工（「跨线程传数据」）
//!
//! ```text
//!  扫描线程（run）            rayon 线程池（3 个）            扫描线程（run）
//!  ─────────────────        ──────────────────────        ──────────────────
//!  1. 走目录树找候选   ──►   2. 每个候选：指纹、ffprobe、   ──►  3. 从 channel 收结果，
//!     和数据库比对            缩略图（慢，并行做）               分批写数据库、送进度
//!                                   │  mpsc::channel  │
//! ```
//! 只有扫描线程碰数据库，线程池只读文件、算东西 → 不用加锁。线程池只开 3 个：HDD 是机械臂，
//! 线程太多反而互相抢着寻道。
//!
//! ## 增量扫描：每个文件属于哪一种
//!
//! | 情况 | 怎么认 | 怎么做 |
//! | --- | --- | --- |
//! | 没变 | 同路径，大小和修改时间都一样 | 跳过（不读文件） |
//! | 内容变了 | 同路径，大小或修改时间不一样 | 重新处理，更新原来那一条 |
//! | 搬家 / 改名 | 新路径，但指纹和某个「文件已经不在原位」的作品一样 | **改原来那一条的路径**，id 不变 → 标签、进度、收藏都保留 |
//! | 可能重复 | 新路径，指纹和某个「原位还在」的作品一样 | 新增一条，算进「可能重复」（M7 的重复检测处理） |
//! | 新作品 | 新路径，指纹也没见过 | 新增 |
//! | 不见了 | 数据库有、这次没扫到 | 记下 `missing_since`，**不删** —— 可能只是暂时搬走，找回来时标签还在 |

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant, UNIX_EPOCH};

use rayon::prelude::*;
use rusqlite::Connection;
use serde::Serialize;
use walkdir::WalkDir;

use crate::error::{msg, now_s, AppResult};
use crate::fingerprint;
use crate::library::{volume_rel, Mounts, ScanTarget};
use crate::media::{self, VideoProbe};
use crate::pages::{ext_of, is_image, natural_cmp, MangaSource, ARCHIVE_EXTS};
use crate::state::AppPaths;
use crate::tools::Tools;
use crate::volume;

pub const VIDEO_EXTS: &[&str] = &["mp4", "m4v", "mkv", "webm", "mov", "avi", "wmv", "flv", "ts", "m2ts"];

/// 送给前端的进度（事件名 `scan://progress`）
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanProgress {
    pub dir_id: i64,
    /// discover（找文件中）/ process（处理中）/ done / cancelled / error
    pub phase: &'static str,
    pub done: usize,
    pub total: usize,
    pub current: String,
    /// 新作品
    pub added: usize,
    /// 同路径、内容变了
    pub updated: usize,
    /// 只是搬过位置 / 改过名（认回原来那一条）
    pub moved: usize,
    /// 和库里另一个作品指纹一样（可能重复）
    pub duplicates: usize,
    /// 这次没扫到、标成「不见了」的
    pub missing: usize,
    /// 没变、跳过的
    pub skipped: usize,
    pub failed: usize,
    pub message: Option<String>,
}

/// 走目录树找到的一个作品候选。rel 是**相对硬盘根目录**的路径
enum Candidate {
    Video { rel: String, path: PathBuf, size: u64, mtime: i64 },
    Archive { rel: String, path: PathBuf, size: u64, mtime: i64 },
    /// 直接放着图片的文件夹 = 一部漫画；pages 已经按自然排序排好
    Folder { rel: String, path: PathBuf, pages: Vec<(PathBuf, u64)>, mtime: i64 },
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
    fn mtime(&self) -> i64 {
        match self {
            Self::Video { mtime, .. } | Self::Archive { mtime, .. } | Self::Folder { mtime, .. } => *mtime,
        }
    }
}

/// 线程池处理完一个候选的结果
struct Processed {
    rel: String,
    name: String,
    format: String,
    size: u64,
    mtime: i64,
    fingerprint: String,
    has_thumb: bool,
    page_count: Option<usize>,
    video: Option<VideoProbe>,
}

/// 数据库里已经有的、在这个目录底下的作品
struct Known {
    id: i64,
    size: i64,
    mtime: i64,
    has_thumb: bool,
}

/// 扫描的入口。在自己的线程里跑（`commands.rs` 负责开线程），跑完才返回。
///
/// 进度通过 `report` 回调送出去：在软件里它会发 Tauri 事件，在测试和 `examples/scan_dir.rs`
/// 里只是记下来或印出来。扫描本身因此不依赖 Tauri。
///
/// `mounts` 是开始扫描时接着的硬盘：认「搬家」时要看原来的位置还在不在。
pub fn run(
    paths: &AppPaths,
    tools: &Tools,
    target: &ScanTarget,
    mounts: &Mounts,
    cancel: &Arc<AtomicBool>,
    report: &dyn Fn(&ScanProgress),
) -> ScanProgress {
    let mut progress = ScanProgress { dir_id: target.dir_id, phase: "discover", ..Default::default() };
    match scan(paths, tools, target, mounts, cancel, &mut progress, report) {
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

fn scan(
    paths: &AppPaths,
    tools: &Tools,
    target: &ScanTarget,
    mounts: &Mounts,
    cancel: &Arc<AtomicBool>,
    progress: &mut ScanProgress,
    report: &dyn Fn(&ScanProgress),
) -> AppResult<()> {
    // 文件夹不在 = 硬盘没接上或被拔掉了。这时候**绝对不能**把作品标成「不见了」
    if !target.root.is_dir() {
        return Err(msg(format!("找不到文件夹 {}（硬盘没接上？）", target.root.display())));
    }
    report(progress);

    // ---- 1. 找候选，和数据库比对 ----
    let candidates = discover(&target.root, &target.dir_rel, &target.kind);
    if cancel.load(Ordering::Relaxed) {
        return Ok(());
    }
    let mut conn = crate::db::open(&paths.db_file)?;
    let known = load_known(&conn, target)?;

    let seen: HashSet<&str> = candidates.iter().map(Candidate::rel).collect();
    let gone: HashSet<i64> = known.iter().filter(|(rel, _)| !seen.contains(rel.as_str())).map(|(_, k)| k.id).collect();

    let mut unchanged = Vec::new();
    let mut todo = Vec::new();
    for c in candidates {
        match known.get(c.rel()) {
            Some(k) if k.size as u64 == c.size() && k.mtime == c.mtime() && k.has_thumb => unchanged.push(k.id),
            _ => todo.push(c),
        }
    }
    progress.skipped = unchanged.len();

    // 没变的：如果之前被标成不见了（例如那时文件夹被暂时改名），现在找回来了
    // 不见了的：先标好，后面「搬家」的判断才认得出它们
    {
        let tx = conn.transaction()?;
        let mut found = tx.prepare("UPDATE item SET missing_since = NULL WHERE id = ?1 AND missing_since IS NOT NULL")?;
        for id in &unchanged {
            found.execute([id])?;
        }
        let mut lost = tx.prepare("UPDATE item SET missing_since = ?1 WHERE id = ?2 AND missing_since IS NULL")?;
        let now = now_s();
        for id in &gone {
            lost.execute((now, id))?;
        }
        drop((found, lost));
        tx.commit()?;
    }

    // 「找不到了」先算全部，等一下认出是搬家的再减掉（同一个文件不会同时算成找不到和搬家）
    progress.missing = gone.len();
    progress.phase = "process";
    progress.total = todo.len();
    report(progress);

    // ---- 2. 交给线程池处理，结果从 channel 送回来 ----
    let (tx, rx) = mpsc::channel::<Result<Processed, (String, String)>>();
    let pool = rayon::ThreadPoolBuilder::new().num_threads(3).build().map_err(|e| msg(e.to_string()))?;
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
        // for_each_with 结束时所有 tx 的复本都被丢掉，下面 `for result in rx` 就会结束
    });

    // ---- 3. 收结果、写数据库 ----
    let mut batch: Vec<Processed> = Vec::new();
    let mut last_report = Instant::now();
    let write = |conn: &mut Connection, batch: &mut Vec<Processed>, progress: &mut ScanProgress| {
        write_batch(conn, target, &known, &gone, mounts, batch, progress)
    };
    for result in rx {
        progress.done += 1;
        match result {
            Ok(item) => {
                progress.current = item.rel.clone();
                batch.push(item);
            }
            Err((rel, err)) => {
                progress.failed += 1;
                progress.current = format!("{rel}：{err}");
            }
        }
        // 一笔一个交易太慢，攒 50 笔写一次
        if batch.len() >= 50 {
            write(&mut conn, &mut batch, progress)?;
        }
        // 进度最多每 100 毫秒送一次，界面不用一秒重画几百次
        if last_report.elapsed() > Duration::from_millis(100) {
            report(progress);
            last_report = Instant::now();
        }
    }
    let _ = worker.join();
    write(&mut conn, &mut batch, progress)?;
    conn.execute("UPDATE library_dir SET last_scan_at = ?1 WHERE id = ?2", (now_s(), target.dir_id))?;
    Ok(())
}

/// 数据库里在这个目录底下的作品（rel_path → 资料）
fn load_known(conn: &Connection, target: &ScanTarget) -> AppResult<HashMap<String, Known>> {
    // 「在目录底下」= rel_path 以「目录/」开头。不用 LIKE：文件名里的 % 和 _ 会被当成万用字符
    let mut stmt = conn.prepare(
        "SELECT rel_path, id, size, mtime, has_thumb FROM item
         WHERE volume_id = ?1 AND kind = ?2
           AND (?3 = '' OR rel_path = ?3 OR substr(rel_path, 1, length(?3) + 1) = ?3 || '/')",
    )?;
    let rows = stmt.query_map((target.volume_id, &target.kind, &target.dir_rel), |r| {
        Ok((r.get(0)?, Known { id: r.get(1)?, size: r.get(2)?, mtime: r.get(3)?, has_thumb: r.get(4)? }))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// 走目录树找候选。漫画：直接放着图片的文件夹、zip / cbz；视频：视频文件。
fn discover(root: &Path, dir_rel: &str, kind: &str) -> Vec<Candidate> {
    let mut out = Vec::new();
    let mut image_dirs: HashMap<PathBuf, (Vec<(PathBuf, u64)>, i64)> = HashMap::new();
    let rel = |path: &Path| volume_rel(dir_rel, &rel_of(root, path));
    let walker = WalkDir::new(root).follow_links(false).into_iter().filter_entry(|e| !is_skipped(e.file_name()));
    for entry in walker.flatten() {
        if !entry.file_type().is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy();
        let ext = ext_of(&name);
        // Windows 上 walkdir 的 metadata 是列目录时顺便拿到的，不用再去读硬盘
        let Ok(meta) = entry.metadata() else { continue };
        let (size, mtime) = (meta.len(), mtime_of(&meta));
        let path = entry.path().to_path_buf();
        if kind == "manga" {
            if is_image(&name) {
                if let Some(parent) = path.parent() {
                    let slot = image_dirs.entry(parent.to_path_buf()).or_default();
                    slot.0.push((path, size));
                    slot.1 = slot.1.max(mtime); // 文件夹的「修改时间」= 里面最新的那一页
                }
            } else if ARCHIVE_EXTS.contains(&ext.as_str()) {
                out.push(Candidate::Archive { rel: rel(&path), path, size, mtime });
            }
        } else if VIDEO_EXTS.contains(&ext.as_str()) {
            out.push(Candidate::Video { rel: rel(&path), path, size, mtime });
        }
    }
    for (dir, (mut pages, mtime)) in image_dirs {
        pages.sort_by(|a, b| natural_cmp(&file_name(&a.0), &file_name(&b.0)));
        out.push(Candidate::Folder { rel: rel(&dir), path: dir, pages, mtime });
    }
    out.sort_by(|a, b| natural_cmp(a.rel(), b.rel()));
    out
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn mtime_of(meta: &std::fs::Metadata) -> i64 {
    meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).unwrap_or(0)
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

fn name_of(path: &Path, is_file: bool) -> String {
    let name = if is_file { path.file_stem() } else { path.file_name() };
    name.map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// 处理一个候选（在线程池里跑）：指纹、信息、缩略图
fn process(candidate: Candidate, tools: &Tools, thumbs_dir: &Path) -> AppResult<Processed> {
    match candidate {
        Candidate::Folder { rel, path, pages, mtime } => {
            let (fingerprint, size) = fingerprint::of_folder(&pages)?;
            let thumb = media::thumb_path(thumbs_dir, &fingerprint);
            let has_thumb = thumb.is_file()
                || pages.first().is_some_and(|(first, _)| {
                    std::fs::read(first).ok().is_some_and(|bytes| media::make_manga_thumb(&bytes, &thumb).is_ok())
                });
            Ok(Processed {
                name: name_of(&path, false),
                rel,
                format: "folder".into(),
                size,
                mtime,
                fingerprint,
                has_thumb,
                page_count: Some(pages.len()),
                video: None,
            })
        }
        Candidate::Archive { rel, path, mtime, .. } => {
            let (fingerprint, size) = fingerprint::of_file(&path)?;
            let format = ext_of(&path.to_string_lossy());
            let source = MangaSource::new(path.clone(), &format);
            let page_count = source.list_pages()?.len();
            let thumb = media::thumb_path(thumbs_dir, &fingerprint);
            let has_thumb = thumb.is_file()
                || (page_count > 0
                    && source.read_page(0).ok().is_some_and(|(bytes, _)| media::make_manga_thumb(&bytes, &thumb).is_ok()));
            Ok(Processed {
                name: name_of(&path, true),
                rel,
                format,
                size,
                mtime,
                fingerprint,
                has_thumb,
                page_count: Some(page_count),
                video: None,
            })
        }
        Candidate::Video { rel, path, mtime, .. } => {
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
            // 悬停预览的雪碧图（12 帧）。失败也没关系：之后鼠标第一次停上去时会再试一次（protocol.rs）
            if let (Some(ffmpeg), Some(duration)) = (&tools.ffmpeg, probe.duration_s) {
                let sprite = media::sprite_path(thumbs_dir, &fingerprint);
                if !sprite.is_file() {
                    let _ = media::make_sprite(ffmpeg, &path, duration, &sprite);
                }
            }
            Ok(Processed {
                name: name_of(&path, true),
                rel,
                format: ext_of(&path.to_string_lossy()),
                size,
                mtime,
                fingerprint,
                has_thumb,
                page_count: None,
                video: Some(probe),
            })
        }
    }
}

/// 一个新路径的作品，指纹和库里已有的作品一样时：它是「搬过来的」还是「另一份复本」？
///
/// 原来那一条已经标成不见了，或者它的硬盘接着、原位置却没有文件 → 搬家，回传它的 id。
/// 原位置还在，或硬盘没接上（没办法确认） → 当成复本，回传 None。
fn find_moved_from(tx: &Connection, fingerprint: &str, kind: &str, mounts: &Mounts) -> AppResult<(Option<i64>, bool)> {
    let mut stmt = tx.prepare(
        "SELECT id, volume_id, rel_path, missing_since IS NOT NULL FROM item
         WHERE fingerprint = ?1 AND kind = ?2 ORDER BY missing_since IS NULL, id",
    )?;
    let rows: Vec<(i64, i64, String, bool)> =
        stmt.query_map((fingerprint, kind), |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<Result<_, _>>()?;
    let same_exists = !rows.is_empty();
    for (id, volume_id, rel, missing) in rows {
        let vanished = missing || mounts.get(&volume_id).is_some_and(|root| !volume::join(root, &rel).exists());
        if vanished {
            return Ok((Some(id), true));
        }
    }
    Ok((None, same_exists))
}

/// 把攒着的一批结果写进数据库（一个交易）
fn write_batch(
    conn: &mut Connection,
    target: &ScanTarget,
    known: &HashMap<String, Known>,
    gone: &HashSet<i64>,
    mounts: &Mounts,
    batch: &mut Vec<Processed>,
    progress: &mut ScanProgress,
) -> AppResult<()> {
    if batch.is_empty() {
        return Ok(());
    }
    let tx = conn.transaction()?;
    let now = now_s();
    for item in batch.drain(..) {
        // 同路径的那一条（内容变了）> 搬过来的那一条 > 新的一条
        let (existing, same_fingerprint) = match known.get(&item.rel) {
            Some(k) => (Some(k.id), false),
            None => find_moved_from(&tx, &item.fingerprint, &target.kind, mounts)?,
        };
        let id = match existing {
            Some(id) => {
                tx.execute(
                    "UPDATE item SET volume_id = ?1, rel_path = ?2, name = ?3, format = ?4, size = ?5, mtime = ?6,
                         fingerprint = ?7, has_thumb = ?8, missing_since = NULL, name_norm = ?10
                     WHERE id = ?9",
                    (target.volume_id, &item.rel, &item.name, &item.format, item.size as i64, item.mtime,
                     &item.fingerprint, item.has_thumb, id, crate::names::norm(&item.name)),
                )?;
                if known.contains_key(&item.rel) {
                    progress.updated += 1;
                } else {
                    progress.moved += 1;
                    // 在同一个目录里搬家：刚才被算进「找不到了」，现在认回来了
                    if gone.contains(&id) {
                        progress.missing -= 1;
                    }
                }
                id
            }
            None => {
                tx.execute(
                    "INSERT INTO item (kind, fingerprint, volume_id, rel_path, name, format, size, mtime, has_thumb, added_at, name_norm)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                    (&target.kind, &item.fingerprint, target.volume_id, &item.rel, &item.name, &item.format,
                     item.size as i64, item.mtime, item.has_thumb, now, crate::names::norm(&item.name)),
                )?;
                if same_fingerprint { progress.duplicates += 1 } else { progress.added += 1 }
                let id = tx.last_insert_rowid();
                // 名字开头有编号（#123456 标题）就顺便记成来源
                crate::sources::ensure_from_name(&tx, id, &target.kind, &item.name)?;
                id
            }
        };
        if let Some(pages) = item.page_count {
            // 页数可能变了，但阅读进度和阅读方向要保留
            tx.execute(
                "INSERT INTO item_manga (item_id, page_count) VALUES (?1, ?2)
                 ON CONFLICT (item_id) DO UPDATE SET page_count = excluded.page_count",
                (id, pages as i64),
            )?;
        }
        if let Some(v) = item.video {
            let playable = media::playable_inline(&item.format, v.codec.as_deref());
            tx.execute(
                "INSERT INTO item_video (item_id, duration_s, width, height, codec, playable_inline)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT (item_id) DO UPDATE SET duration_s = excluded.duration_s, width = excluded.width,
                     height = excluded.height, codec = excluded.codec, playable_inline = excluded.playable_inline",
                (id, v.duration_s, v.width, v.height, &v.codec, playable),
            )?;
        }
    }
    tx.commit()?;
    Ok(())
}
