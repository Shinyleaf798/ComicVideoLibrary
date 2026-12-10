//! 扫描的整合测试：在暂存目录里做一个小小的漫画库，模拟搬家、改名、复制、删除、硬盘离线，
//! 检查数据库里的作品**还是原来那一条**（id 不变 = 标签、评分、进度都保留）。
//!
//! 只用漫画（图片文件夹 + cbz），不需要 ffmpeg。

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use mylibrary_lib::library::{self, Mounts};
use mylibrary_lib::scan::{self, ScanProgress};
use mylibrary_lib::state::AppPaths;
use mylibrary_lib::tools::Tools;
use rusqlite::Connection;

/// 一个测试用的「媒体库」：资料目录 + 漫画文件夹，都在暂存区，测完自动删掉
struct Lib {
    _tmp: tempfile::TempDir,
    paths: AppPaths,
    manga: PathBuf,
    dir_id: i64,
}

impl Lib {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("data");
        let paths = AppPaths { db_file: data.join("library.db"), thumbs_dir: data.join("thumbs"), data_dir: data };
        fs::create_dir_all(&paths.thumbs_dir).unwrap();
        let mut conn = mylibrary_lib::db::open(&paths.db_file).unwrap();
        mylibrary_lib::db::migrate(&mut conn).unwrap();

        let manga = tmp.path().join("漫画");
        fs::create_dir_all(&manga).unwrap();
        make_folder(&manga.join("作者A/作品一"), 3, 1);
        make_folder(&manga.join("作品二"), 2, 2);
        make_cbz(&manga.join("[nh123456] 作品三.cbz"), 4, 3);

        let dir_id = library::add_dir(&conn, &manga, "manga").unwrap();
        Self { _tmp: tmp, paths, manga, dir_id }
    }

    fn conn(&self) -> Connection {
        mylibrary_lib::db::open(&self.paths.db_file).unwrap()
    }

    fn mounts(&self) -> Mounts {
        library::refresh_mounts(&self.conn()).unwrap()
    }

    fn scan(&self) -> ScanProgress {
        let mounts = self.mounts();
        let target = library::scan_target(&self.conn(), self.dir_id, &mounts).unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        let result = scan::run(&self.paths, &Tools::default(), &target, &mounts, &cancel, &|_| {});
        assert_eq!(result.phase, "done", "{:?}", result.message);
        result
    }

    /// 作品名 → (id, rel_path, 是否标成找不到)
    fn item(&self, name: &str) -> Option<(i64, String, bool)> {
        self.conn()
            .query_row(
                "SELECT id, rel_path, missing_since IS NOT NULL FROM item WHERE name = ?1",
                [name],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .ok()
    }

    fn count(&self) -> i64 {
        self.conn().query_row("SELECT COUNT(*) FROM item", [], |r| r.get(0)).unwrap()
    }
}

/// 一张小小的 PNG。seed 不同 → 内容不同 → 指纹不同
fn png(seed: u8, page: u8) -> Vec<u8> {
    let img = image::RgbImage::from_fn(8, 12, |x, y| image::Rgb([seed, page, (x * 16 + y) as u8]));
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

fn make_folder(dir: &Path, pages: u8, seed: u8) {
    fs::create_dir_all(dir).unwrap();
    for p in 1..=pages {
        fs::write(dir.join(format!("{p}.png")), png(seed, p)).unwrap();
    }
}

fn make_cbz(file: &Path, pages: u8, seed: u8) {
    let mut zip = zip::ZipWriter::new(fs::File::create(file).unwrap());
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for p in 1..=pages {
        zip.start_file(format!("{p:03}.png"), opts).unwrap();
        zip.write_all(&png(seed, p)).unwrap();
    }
    zip.finish().unwrap();
}

#[test]
fn first_scan_adds_everything_with_thumbs() {
    let lib = Lib::new();
    let r = lib.scan();
    assert_eq!((r.added, r.moved, r.duplicates, r.missing, r.failed), (3, 0, 0, 0, 0));
    let (_, rel, missing) = lib.item("作品一").unwrap();
    assert!(rel.ends_with("漫画/作者A/作品一"), "存的是相对硬盘根目录的路径：{rel}");
    assert!(!missing);
    let thumbs: i64 = lib.conn().query_row("SELECT SUM(has_thumb) FROM item", [], |r| r.get(0)).unwrap();
    assert_eq!(thumbs, 3);
    let pages: i64 = lib
        .conn()
        .query_row("SELECT page_count FROM item_manga JOIN item ON id = item_id WHERE name = '[nh123456] 作品三'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(pages, 4);
}

#[test]
fn second_scan_skips_unchanged() {
    let lib = Lib::new();
    lib.scan();
    let r = lib.scan();
    assert_eq!((r.added, r.updated, r.moved, r.skipped, r.total), (0, 0, 0, 3, 0));
}

#[test]
fn rename_and_move_keep_the_same_item() {
    let lib = Lib::new();
    lib.scan();
    let (id1, ..) = lib.item("作品一").unwrap();
    let (id3, ..) = lib.item("[nh123456] 作品三").unwrap();
    // 给作品打分，搬家后要还在
    lib.conn().execute("UPDATE item SET rating = 5 WHERE id = ?1", [id1]).unwrap();

    // 改文件夹名 + 把 cbz 搬进子文件夹并改名
    fs::rename(lib.manga.join("作者A/作品一"), lib.manga.join("作者A/作品一（改名）")).unwrap();
    fs::create_dir_all(lib.manga.join("整理过")).unwrap();
    fs::rename(lib.manga.join("[nh123456] 作品三.cbz"), lib.manga.join("整理过/作品三.cbz")).unwrap();

    let r = lib.scan();
    assert_eq!((r.added, r.moved, r.missing, r.duplicates), (0, 2, 0, 0), "{r:?}");
    assert_eq!(lib.count(), 3, "没有多出新的一条");
    let (new_id1, rel1, missing1) = lib.item("作品一（改名）").unwrap();
    assert_eq!(new_id1, id1);
    assert!(rel1.ends_with("作者A/作品一（改名）"));
    assert!(!missing1);
    assert_eq!(lib.item("作品三").unwrap().0, id3);
    let rating: i64 = lib.conn().query_row("SELECT rating FROM item WHERE id = ?1", [id1], |r| r.get(0)).unwrap();
    assert_eq!(rating, 5, "评分跟着作品走");
}

#[test]
fn copy_is_a_duplicate_not_a_move() {
    let lib = Lib::new();
    lib.scan();
    // 原位还在，另外复制一份
    make_folder(&lib.manga.join("复本/作品二"), 2, 2);
    let r = lib.scan();
    assert_eq!((r.added, r.moved, r.duplicates), (0, 0, 1), "{r:?}");
    assert_eq!(lib.count(), 4);
}

#[test]
fn deleted_is_marked_missing_and_found_again() {
    let lib = Lib::new();
    lib.scan();
    let (id2, ..) = lib.item("作品二").unwrap();

    // 暂时搬到媒体库外面 → 不见了，但记录还在
    let outside = lib.manga.parent().unwrap().join("暂时放这里");
    fs::rename(lib.manga.join("作品二"), &outside).unwrap();
    let r = lib.scan();
    assert_eq!((r.missing, r.added), (1, 0), "{r:?}");
    let (id, _, missing) = lib.item("作品二").unwrap();
    assert_eq!(id, id2);
    assert!(missing, "标成找不到");

    // 搬回来 → 认回来，不是新的一条
    fs::rename(&outside, lib.manga.join("作品二")).unwrap();
    let r = lib.scan();
    assert_eq!((r.missing, r.added, r.moved), (0, 0, 0), "{r:?}");
    let (id, _, missing) = lib.item("作品二").unwrap();
    assert_eq!(id, id2);
    assert!(!missing);
}

#[test]
fn missing_item_found_in_a_new_place() {
    let lib = Lib::new();
    lib.scan();
    let (id2, ..) = lib.item("作品二").unwrap();
    let outside = lib.manga.parent().unwrap().join("暂时放这里");
    fs::rename(lib.manga.join("作品二"), &outside).unwrap();
    lib.scan(); // 标成找不到
    // 过一阵子放回媒体库的另一个地方、换个名字
    fs::rename(&outside, lib.manga.join("作品二 新位置")).unwrap();
    let r = lib.scan();
    assert_eq!((r.moved, r.added, r.missing), (1, 0, 0), "{r:?}");
    let (id, _, missing) = lib.item("作品二 新位置").unwrap();
    assert_eq!(id, id2);
    assert!(!missing);
}

#[test]
fn offline_volume_marks_nothing_missing() {
    let lib = Lib::new();
    lib.scan();
    // 硬盘没接上：scan_target 直接拒绝，叫用户接上
    let err = library::scan_target(&lib.conn(), lib.dir_id, &Mounts::new()).unwrap_err();
    assert!(err.to_string().contains("请接上"), "{err}");

    // 目录本身不见了（例如整个文件夹被拔掉 / 改名）：扫描出错，什么都不标成找不到
    let mounts = lib.mounts();
    let mut target = library::scan_target(&lib.conn(), lib.dir_id, &mounts).unwrap();
    target.root = target.root.with_file_name("不存在的文件夹");
    let r = scan::run(&lib.paths, &Tools::default(), &target, &mounts, &Arc::new(AtomicBool::new(false)), &|_| {});
    assert_eq!(r.phase, "error");
    let missing: i64 = lib.conn().query_row("SELECT COUNT(missing_since) FROM item", [], |r| r.get(0)).unwrap();
    assert_eq!(missing, 0);
}

#[test]
fn name_search_index_follows_titles() {
    // FTS5 触发器：写标题 / 实体名称时，搜索索引跟着变
    let lib = Lib::new();
    lib.scan();
    let conn = lib.conn();
    let (id1, ..) = lib.item("作品一").unwrap();
    conn.execute("INSERT INTO item_title (item_id, lang, value, value_norm) VALUES (?1, 'ja', 'サンプル作品', 'サンプル作品')", [id1]).unwrap();
    conn.execute("INSERT INTO entity (kind) VALUES ('author')", []).unwrap();
    let author = conn.last_insert_rowid();
    conn.execute("INSERT INTO entity_name (entity_id, lang, value, value_norm) VALUES (?1, 'ja-Latn', 'Sample Author', 'sample author')", [author]).unwrap();

    let hits = |q: &str| -> Vec<(String, i64)> {
        let mut stmt = conn.prepare("SELECT owner_kind, owner_id FROM name_fts WHERE name_fts MATCH ?1 ORDER BY owner_kind").unwrap();
        stmt.query_map([q], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(Result::unwrap).collect()
    };
    assert_eq!(hits("\"ンプル\""), vec![("item".to_owned(), id1)]);
    assert_eq!(hits("\"author\""), vec![("entity".to_owned(), author)]);

    conn.execute("UPDATE entity_name SET value_norm = 'renamed person' WHERE entity_id = ?1", [author]).unwrap();
    assert!(hits("\"author\"").is_empty());
    conn.execute("DELETE FROM item WHERE id = ?1", [id1]).unwrap(); // 级联删掉标题 → 触发器删掉索引
    assert!(hits("\"ンプル\"").is_empty());
}
