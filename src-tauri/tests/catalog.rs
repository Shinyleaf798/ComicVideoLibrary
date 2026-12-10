//! 名称、标签、搜索、从文件夹生成标签（M4）的整合测试。用暂存区的资料库，不碰真正的资料。

use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use mylibrary_lib::catalog::{self, NameInput, Title};
use mylibrary_lib::library;
use mylibrary_lib::scan;
use mylibrary_lib::search;
use mylibrary_lib::state::AppPaths;
use mylibrary_lib::tools::Tools;
use rusqlite::Connection;

fn png() -> Vec<u8> {
    let img = image::RgbImage::from_fn(4, 6, |x, y| image::Rgb([x as u8 * 40, y as u8 * 30, 7]));
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

fn folder(root: &Path, rel: &str, seed: u8) {
    let dir = root.join(rel);
    fs::create_dir_all(&dir).unwrap();
    let mut bytes = png();
    bytes.push(seed); // 每部内容不同 → 指纹不同
    fs::write(dir.join("1.png"), bytes).unwrap();
}

/// 小漫画库：照用户真实的分类方式放
fn setup() -> (tempfile::TempDir, Connection, i64) {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let paths = AppPaths { db_file: data.join("library.db"), thumbs_dir: data.join("thumbs"), data_dir: data };
    fs::create_dir_all(&paths.thumbs_dir).unwrap();
    let mut conn = mylibrary_lib::db::open(&paths.db_file).unwrap();
    mylibrary_lib::db::migrate(&mut conn).unwrap();

    let root = tmp.path().join("nhentai漫画");
    folder(&root, "作者系列/emori uki/富豪一族/#401909 富豪一族のムコ 1", 1);
    folder(&root, "作者系列/emori uki/#402000 単発作品", 2);
    folder(&root, "动漫系列/FGO/源赖光/#455555 源頼光", 3);
    folder(&root, "标签系列/NTR/#466666 寝取られ", 4);
    folder(&root, "Other/491201 [Another Story] Fallen", 5);
    let dir_id = library::add_dir(&conn, &root, "manga").unwrap();
    let mounts = library::refresh_mounts(&conn).unwrap();
    let target = library::scan_target(&conn, dir_id, &mounts).unwrap();
    let r = scan::run(&paths, &Tools::default(), &target, &mounts, &Arc::new(AtomicBool::new(false)), &|_| {});
    assert_eq!(r.added, 5, "{r:?}");
    (tmp, conn, dir_id)
}

fn entity_names(conn: &Connection, kind: &str) -> Vec<String> {
    let mut v: Vec<String> =
        catalog::list_entities(conn, "manga", Some(kind)).unwrap().iter().map(|e| e.names[0].value.clone()).collect();
    v.sort();
    v
}

#[test]
fn folder_names_become_tags() {
    let (_tmp, conn, dir_id) = setup();
    let r = mylibrary_lib::folder_tags::import(&conn, dir_id).unwrap();
    assert_eq!(r.items, 5);
    assert_eq!(r.sources_added, 5, "五部都有编号");
    assert_eq!(entity_names(&conn, "author"), vec!["emori uki"]);
    assert_eq!(entity_names(&conn, "series"), vec!["富豪一族"], "系列 = 同一部作品分好几集");
    assert_eq!(entity_names(&conn, "parody"), vec!["FGO"], "作品 = 出自哪部动漫 / 游戏");
    assert_eq!(entity_names(&conn, "character"), vec!["源赖光"]);
    assert_eq!(entity_names(&conn, "tag"), vec!["NTR"]);
    // emori uki 用在两部作品上
    let author = &catalog::list_entities(&conn, "manga", Some("author")).unwrap()[0];
    assert_eq!(author.item_count, 2);
    assert_eq!(author.names[0].lang.as_deref(), Some("ja-Latn"), "作者的英文字母名当罗马字");

    // 再跑一次：什么都不会多
    let again = mylibrary_lib::folder_tags::import(&conn, dir_id).unwrap();
    assert_eq!((again.entities_created, again.links_added, again.sources_added), (0, 0, 0));
}

#[test]
fn search_finds_by_name_entity_and_number() {
    let (_tmp, conn, dir_id) = setup();
    mylibrary_lib::folder_tags::import(&conn, dir_id).unwrap();

    // 作者名，顺序反过来、拼法不同也找得到
    let r = search::search(&conn, "uki emori", "manga", 100).unwrap();
    assert_eq!(r.entities.len(), 1);
    assert_eq!(r.items.len(), 2);
    assert!(r.items.iter().all(|i| i.reason.contains("通过作者")), "{:?}", r.items);

    // 编号（#123456 或 123456）
    let r = search::search(&conn, "#401909", "manga", 100).unwrap();
    assert!(r.items[0].reason.contains("nhentai 编号"), "{:?}", r.items);

    // 文件名：片假名、平假名都行
    let r = search::search(&conn, "むこ", "manga", 100).unwrap();
    assert_eq!(r.items.len(), 1, "{:?}", r.items);
    assert_eq!(r.items[0].reason, "匹配：文件名");
}

#[test]
fn titles_and_romaji() {
    let (_tmp, conn, _) = setup();
    let id: i64 = conn.query_row("SELECT id FROM item ORDER BY id LIMIT 1", [], |r| r.get(0)).unwrap();
    catalog::save_item_titles(
        &conn,
        id,
        vec![
            Title { lang: "zh".into(), value: "富豪一族的女婿".into(), is_auto: false },
            Title { lang: "ja".into(), value: "東京".into(), is_auto: false },
        ],
    )
    .unwrap();
    let titles = catalog::item_titles(&conn, id).unwrap();
    let romaji = titles.iter().find(|t| t.lang == "ja-Latn").expect("自动生成罗马字");
    assert!(romaji.is_auto);
    // 显示顺序：默认中文优先
    let shown: String = conn
        .query_row(&format!("SELECT {} FROM item i WHERE i.id = ?1", catalog::title_sql(&catalog::name_order(&conn))), [id], |r| r.get(0))
        .unwrap();
    assert_eq!(shown, "富豪一族的女婿");
    // 搜罗马字找得到（「匹配：罗马字」）
    let r = search::search(&conn, "tokyo", "manga", 10).unwrap();
    assert_eq!(r.items[0].reason, "匹配：罗马字");

    // 使用者自己改过的罗马字，重新生成时不会被覆盖
    catalog::save_item_titles(
        &conn,
        id,
        vec![
            Title { lang: "ja".into(), value: "東京".into(), is_auto: false },
            Title { lang: "ja-Latn".into(), value: "Edo".into(), is_auto: false },
        ],
    )
    .unwrap();
    catalog::regen_romaji(&conn).unwrap();
    let titles = catalog::item_titles(&conn, id).unwrap();
    assert_eq!(titles.iter().find(|t| t.lang == "ja-Latn").unwrap().value, "Edo");
}

#[test]
fn merge_keeps_names_and_items() {
    let (_tmp, conn, _) = setup();
    let ids: Vec<i64> = conn.prepare("SELECT id FROM item ORDER BY id").unwrap().query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
    let name = |lang: &str, value: &str| NameInput { lang: Some(lang.into()), value: value.into(), is_alias: false, is_auto: false };
    let a = catalog::create_entity(&conn, "manga", "character", vec![name("zh", "初音未来")]).unwrap();
    let b = catalog::create_entity(&conn, "manga", "character", vec![name("ja", "初音ミク")]).unwrap();
    catalog::link(&conn, ids[0], a, true).unwrap();
    catalog::link(&conn, ids[1], b, true).unwrap();

    catalog::merge_entities(&conn, a, &[b]).unwrap();
    let merged = catalog::get_entity(&conn, a).unwrap();
    assert_eq!(merged.item_count, 2);
    assert!(merged.names.iter().any(|n| n.value == "初音ミク" && n.lang.as_deref() == Some("ja")));
    assert!(merged.names.iter().any(|n| n.lang.as_deref() == Some("ja-Latn") && n.is_auto), "合并后补上罗马字");
    assert!(catalog::get_entity(&conn, b).is_err(), "被合并的那个删掉了");
    // 用罗马字也找得到
    let found = catalog::suggest_entities(&conn, "manga", "character", "miku", 5).unwrap();
    assert_eq!(found[0].id, a);
}

#[test]
fn manga_and_video_tags_are_separate() {
    let (_tmp, conn, _) = setup();
    let manga_item: i64 = conn.query_row("SELECT id FROM item ORDER BY id LIMIT 1", [], |r| r.get(0)).unwrap();
    let name = || vec![NameInput { lang: Some("en".into()), value: "NTR".into(), is_alias: false, is_auto: false }];
    let m = catalog::create_entity(&conn, "manga", "tag", name()).unwrap();
    let v = catalog::create_entity(&conn, "video", "tag", name()).unwrap();
    assert_ne!(m, v, "同名也是两个标签");
    assert_eq!(catalog::find_entity(&conn, "video", "tag", "ntr").unwrap(), Some(v));
    assert_eq!(catalog::list_entities(&conn, "video", Some("tag")).unwrap().len(), 1);
    // 视频的标签不能给漫画
    assert!(catalog::link(&conn, manga_item, v, true).is_err());
    catalog::link(&conn, manga_item, m, true).unwrap();
    // 不同边的不能合并
    assert!(catalog::merge_entities(&conn, m, &[v]).is_err());

    // 以前共用的（同时连着漫画和视频）开软件时拆成两个
    conn.execute(
        "INSERT INTO item (kind, fingerprint, volume_id, rel_path, name, format, size, mtime, added_at)
         SELECT 'video', 'fp-video', volume_id, 'x/v.mp4', 'v', 'mp4', 1, 0, 0 FROM item LIMIT 1",
        [],
    )
    .unwrap();
    let video_item = conn.last_insert_rowid();
    conn.execute("INSERT INTO item_entity (item_id, entity_id) VALUES (?1, ?2)", [video_item, m]).unwrap(); // 绕过检查，模拟旧资料
    assert_eq!(catalog::split_mixed_scopes(&conn).unwrap(), 1);
    let on_video = catalog::item_entities(&conn, video_item).unwrap();
    assert_eq!(on_video[0].scope, "video");
    assert_ne!(on_video[0].id, m);
    assert_eq!(catalog::get_entity(&conn, m).unwrap().item_count, 1, "原来那个只剩漫画");
}

#[test]
fn migration_7_moves_anime_series_to_parody() {
    // 模拟升级前（第 6 版）的资料：动漫系列底下的被记成「系列」
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("old.db");
    {
        let mut conn = mylibrary_lib::db::open(&path).unwrap();
        mylibrary_lib::db::migrate(&mut conn).unwrap();
        conn.pragma_update(None, "user_version", 6).unwrap();
        // 把 entity 表换回第 6 版的样子（没有 parody）
        conn.execute_batch(
            "PRAGMA foreign_keys = OFF;
             DROP TABLE entity;
             CREATE TABLE entity (id INTEGER PRIMARY KEY,
                 kind TEXT NOT NULL CHECK (kind IN ('author','series','character','tag','actor','language','category','site')),
                 scope TEXT NOT NULL DEFAULT 'manga');
             PRAGMA foreign_keys = ON;",
        )
        .unwrap();
        conn.execute("INSERT INTO volume (key, label, last_mount_path, last_seen_at) VALUES ('k', 'HDD', 'X:\\', 0)", []).unwrap();
        for (i, rel) in ["Seed/nhentai漫画/动漫系列/FGO/a", "Seed/nhentai漫画/作者系列/x/富豪一族/b"].iter().enumerate() {
            conn.execute(
                "INSERT INTO item (id, kind, fingerprint, volume_id, rel_path, name, format, size, mtime, added_at)
                 VALUES (?1, 'manga', ?2, 1, ?3, 'n', 'folder', 1, 0, 0)",
                (i as i64 + 1, format!("fp{i}"), rel),
            )
            .unwrap();
            conn.execute("INSERT INTO entity (id, kind) VALUES (?1, 'series')", [i as i64 + 1]).unwrap();
            conn.execute(
                "INSERT INTO entity_name (entity_id, lang, value, value_norm) VALUES (?1, 'en', ?2, ?2)",
                (i as i64 + 1, ["FGO", "富豪一族"][i]),
            )
            .unwrap();
            conn.execute("INSERT INTO item_entity (item_id, entity_id) VALUES (?1, ?1)", [i as i64 + 1]).unwrap();
        }
    }
    let mut conn = mylibrary_lib::db::open(&path).unwrap();
    mylibrary_lib::db::migrate(&mut conn).unwrap();
    let kind = |id: i64| -> String { conn.query_row("SELECT kind FROM entity WHERE id = ?1", [id], |r| r.get(0)).unwrap() };
    assert_eq!(kind(1), "parody", "动漫系列底下的 → 作品");
    assert_eq!(kind(2), "series", "作者底下的系列不动");
    let names: i64 = conn.query_row("SELECT COUNT(*) FROM entity_name", [], |r| r.get(0)).unwrap();
    assert_eq!(names, 2, "重建表时名称没有被连带删掉");
    let links: i64 = conn.query_row("SELECT COUNT(*) FROM item_entity", [], |r| r.get(0)).unwrap();
    assert_eq!(links, 2);
    let fk: bool = conn.pragma_query_value(None, "foreign_keys", |r| r.get(0)).unwrap();
    assert!(fk, "外键检查要重新打开");
}

#[test]
fn category_folder_can_be_deeper() {
    // 用户加的是上一层（E:\Seed），路径是 nhentai漫画/作者系列/…：分类文件夹在第 2 层也要认得
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let paths = AppPaths { db_file: data.join("library.db"), thumbs_dir: data.join("thumbs"), data_dir: data };
    fs::create_dir_all(&paths.thumbs_dir).unwrap();
    let mut conn = mylibrary_lib::db::open(&paths.db_file).unwrap();
    mylibrary_lib::db::migrate(&mut conn).unwrap();
    let seed = tmp.path().join("Seed");
    folder(&seed, "nhentai漫画/作者系列/emori uki/#401909 作品", 1);
    folder(&seed, "nhentai漫画/动漫系列/FGO/#455555 源頼光", 2);
    let dir_id = library::add_dir(&conn, &seed, "manga").unwrap();
    let mounts = library::refresh_mounts(&conn).unwrap();
    let target = library::scan_target(&conn, dir_id, &mounts).unwrap();
    scan::run(&paths, &Tools::default(), &target, &mounts, &Arc::new(AtomicBool::new(false)), &|_| {});

    let r = mylibrary_lib::folder_tags::import(&conn, dir_id).unwrap();
    assert_eq!(r.links_added, 2, "{r:?}");
    assert_eq!(entity_names(&conn, "author"), vec!["emori uki"]);
    assert_eq!(entity_names(&conn, "parody"), vec!["FGO"]);
}
