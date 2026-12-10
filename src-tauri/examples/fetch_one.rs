//! 对一份资料库里的一部作品按编号抓资料，印出建议，再照默认勾的套用（开发用）。
//!
//! ```text
//! cargo run --example fetch_one -- <资料目录> <nhentai 编号>
//! ```

use std::path::PathBuf;

use mylibrary_lib::fetch;
use mylibrary_lib::state::{AppPaths, AppState};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let data_dir = PathBuf::from(&args[1]);
    let number = &args[2];
    let paths = AppPaths { db_file: data_dir.join("library.db"), thumbs_dir: data_dir.join("thumbs"), data_dir };
    let state = AppState::open(paths).unwrap();
    let conn = state.conn().unwrap();
    let item_id: i64 = conn.query_row("SELECT item_id FROM source WHERE external_id = ?1 LIMIT 1", [number], |r| r.get(0)).unwrap();
    let prefs = fetch::prefs(&conn);
    let gallery = fetch::fetch_nhentai(number, prefs.interval).unwrap();
    let p = fetch::propose(&conn, item_id, &gallery, &prefs).unwrap();
    println!("标题：");
    for t in &p.titles {
        println!("  [{}] {} {:?} → {}", if t.checked { "✓" } else { " " }, t.lang, t.current, t.fetched);
    }
    println!("标签：");
    for e in &p.entities {
        let state = if e.linked { "已经有了".to_owned() } else if e.skipped { "跳过".to_owned() } else if let Some(x) = &e.existing { format!("连到现有 #{}", x.id) } else { "新建".to_owned() };
        println!("  [{}] {:<9} {:<22} 中文={:<8} {state}", if e.checked { "✓" } else { " " }, e.kind, e.name, e.zh.clone().unwrap_or_default());
    }
    let changed = fetch::auto_apply(&conn, &p).unwrap();
    println!("\n套用了 {changed} 处。现在这部的标签：");
    for e in mylibrary_lib::catalog::item_entities(&conn, item_id).unwrap() {
        let names: Vec<String> = e.names.iter().map(|n| format!("{}:{}", n.lang.clone().unwrap_or("别名".into()), n.value)).collect();
        println!("  {:<9} {}", e.kind, names.join("  "));
    }
}
