//! 只升级一份资料库（开发用）：`cargo run --example migrate_only -- <资料目录>`
fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).expect("资料目录"));
    let mut conn = mylibrary_lib::db::open(&dir.join("library.db")).unwrap();
    mylibrary_lib::db::migrate(&mut conn).unwrap();
    println!("升级到第 {} 版", conn.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap());
}
