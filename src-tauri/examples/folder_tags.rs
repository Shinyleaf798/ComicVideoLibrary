//! 对一份资料库跑「从文件夹名生成标签」，再试几个搜索（开发用，不开窗口）。
//!
//! ```text
//! cargo run --example folder_tags -- <资料目录> [搜索词…]
//! ```

use std::path::PathBuf;

use mylibrary_lib::state::{AppPaths, AppState};
use mylibrary_lib::{catalog, folder_tags, search};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let data_dir = PathBuf::from(args.get(1).expect("用法：folder_tags <资料目录> [搜索词…]"));
    let paths = AppPaths { db_file: data_dir.join("library.db"), thumbs_dir: data_dir.join("thumbs"), data_dir };
    let state = AppState::open(paths).expect("开数据库失败"); // 会顺便升级资料库、补文件名搜索键
    let conn = state.conn().unwrap();

    let dirs: Vec<(i64, String)> = conn
        .prepare("SELECT id, rel_path FROM library_dir WHERE kind = 'manga'")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    for (id, rel) in dirs {
        let started = std::time::Instant::now();
        let r = folder_tags::import(&conn, id).unwrap();
        println!("{rel}: {r:?}  ({:.2} 秒)", started.elapsed().as_secs_f64());
    }
    for kind in catalog::ENTITY_KINDS {
        let list = catalog::list_entities(&conn, "manga", Some(kind)).unwrap();
        if list.is_empty() {
            continue;
        }
        let top: Vec<String> = list.iter().take(6).map(|e| format!("{}({})", e.names[0].value, e.item_count)).collect();
        println!("{kind}: {} 个，例如 {}", list.len(), top.join("、"));
    }
    for q in args.iter().skip(2) {
        let started = std::time::Instant::now();
        let r = search::search(&conn, q, "manga", 1000).unwrap();
        println!(
            "\n搜「{q}」：{} 个标签、{} 部（{:.0} 毫秒）",
            r.entities.len(),
            r.items.len(),
            started.elapsed().as_secs_f64() * 1000.0
        );
        for e in r.entities.iter().take(3) {
            println!("  标签 {}「{}」{} 部 · {}", e.entity.kind, e.entity.names[0].value, e.entity.item_count, e.reason);
        }
        for h in r.items.iter().take(3) {
            let name: String = conn.query_row("SELECT name FROM item WHERE id = ?1", [h.id], |r| r.get(0)).unwrap();
            println!("  作品 {} · {}", name.chars().take(40).collect::<String>(), h.reason);
        }
    }
}
