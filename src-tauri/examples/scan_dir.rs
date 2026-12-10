//! 不开窗口、直接扫一个文件夹，用来检查扫描结果（开发用）。
//!
//! ```text
//! cargo run --example scan_dir -- <文件夹> <manga|video> [资料目录]
//! ```
//! 资料目录默认是系统暂存区里的 `mylibrary-scan-test`（不会动到软件真正的数据库）。

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Instant;

use mylibrary_lib::pages::MangaSource;
use mylibrary_lib::state::{AppPaths, AppState};
use mylibrary_lib::{error::now_s, scan};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (Some(root), Some(kind)) = (args.get(1), args.get(2)) else {
        eprintln!("用法：scan_dir <文件夹> <manga|video> [资料目录]");
        std::process::exit(2);
    };
    let data_dir = args.get(3).map(PathBuf::from).unwrap_or_else(|| std::env::temp_dir().join("mylibrary-scan-test"));
    let paths = AppPaths { db_file: data_dir.join("library.db"), thumbs_dir: data_dir.join("thumbs"), data_dir };
    let state = AppState::open(paths).expect("开数据库失败");
    println!("资料目录：{}\n外部程序：{:?}", state.paths.data_dir.display(), state.tools);

    let conn = state.conn().unwrap();
    conn.execute(
        "INSERT INTO library_dir (path, kind, added_at) VALUES (?1, ?2, ?3) ON CONFLICT (path) DO NOTHING",
        (root, kind, now_s()),
    )
    .unwrap();
    let dir_id: i64 = conn.query_row("SELECT id FROM library_dir WHERE path = ?1", [root], |r| r.get(0)).unwrap();

    let started = Instant::now();
    let cancel = Arc::new(AtomicBool::new(false));
    let result = scan::run(&state.paths, &state.tools, dir_id, &PathBuf::from(root), kind, &cancel, &|p| {
        if p.phase == "process" && p.done % 10 == 0 && p.done > 0 {
            println!("  {}/{}  {}", p.done, p.total, p.current);
        }
    });
    println!(
        "\n结果：{}  新增 {} · 更新 {} · 跳过 {} · 失败 {}  用时 {:.1} 秒{}",
        result.phase,
        result.added,
        result.updated,
        result.skipped,
        result.failed,
        started.elapsed().as_secs_f64(),
        result.message.map(|m| format!("\n错误：{m}")).unwrap_or_default()
    );

    // 抽几条看看
    let mut stmt = conn
        .prepare(
            "SELECT i.title, i.format, i.has_thumb, m.page_count, v.duration_s, v.width, v.height, v.codec, v.playable_inline, i.rel_path
             FROM item i LEFT JOIN item_manga m ON m.item_id = i.id LEFT JOIN item_video v ON v.item_id = i.id
             WHERE i.dir_id = ?1 ORDER BY i.id LIMIT 8",
        )
        .unwrap();
    let rows = stmt
        .query_map([dir_id], |r| {
            Ok(format!(
                "  [{}] 缩略图={} 页={:?} 时长={:?} {:?}x{:?} {:?} 内置可放={:?}  {}",
                r.get::<_, String>(1)?,
                r.get::<_, bool>(2)?,
                r.get::<_, Option<i64>>(3)?,
                r.get::<_, Option<f64>>(4)?.map(|d| d.round()),
                r.get::<_, Option<i64>>(5)?,
                r.get::<_, Option<i64>>(6)?,
                r.get::<_, Option<String>>(7)?,
                r.get::<_, Option<bool>>(8)?,
                r.get::<_, String>(0)?,
            ))
        })
        .unwrap();
    for row in rows {
        println!("{}", row.unwrap());
    }
    let (count, thumbs): (i64, i64) = conn
        .query_row("SELECT COUNT(*), SUM(has_thumb) FROM item WHERE dir_id = ?1", [dir_id], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap();
    println!("共 {count} 部，{thumbs} 部有缩略图");

    // 漫画：试读第一部的第 1 页（和 media://item/{id}/page/1 走同一段代码）
    if kind == "manga" {
        let (rel, format): (String, String) = conn
            .query_row("SELECT rel_path, format FROM item WHERE dir_id = ?1 ORDER BY id LIMIT 1", [dir_id], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap();
        let mut path = PathBuf::from(root);
        path.extend(rel.split('/'));
        let (bytes, mime) = MangaSource::new(path, &format).read_page(0).unwrap();
        println!("读第 1 页：{} 字节，{mime}", bytes.len());
    }
}
