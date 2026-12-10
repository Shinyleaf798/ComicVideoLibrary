//! 印出一份资料库的合并建议（开发用）：`cargo run --example merge_suggestions -- <资料目录>`

use mylibrary_lib::catalog;

fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).expect("资料目录"));
    let conn = mylibrary_lib::db::open(&dir.join("library.db")).unwrap();
    for scope in ["manga", "video"] {
        for (keep, merge, shared) in catalog::merge_suggestions(&conn, scope).unwrap() {
            println!("{scope}/{}: 「{}」({}) ← 「{}」({})  共同 {shared} 部", keep.kind, keep.names[0].value, keep.item_count, merge.names[0].value, merge.item_count);
        }
    }
}
