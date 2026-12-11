//! M5：多条件筛选、收藏夹、智能收藏夹、批量编辑与撤销、从库里移除。用暂存区的资料库。

use mylibrary_lib::batch::{self, BatchOp};
use mylibrary_lib::catalog::{self, NameInput};
use mylibrary_lib::collections;
use mylibrary_lib::filter::{self, FilterQuery};
use rusqlite::Connection;

fn setup() -> (tempfile::TempDir, Connection, Vec<i64>) {
    let tmp = tempfile::tempdir().unwrap();
    let mut conn = mylibrary_lib::db::open(&tmp.path().join("library.db")).unwrap();
    mylibrary_lib::db::migrate(&mut conn).unwrap();
    conn.execute("INSERT INTO volume (key, label, last_mount_path, last_seen_at) VALUES ('k', 'HDD', 'X:\', 0)", []).unwrap();
    let mut ids = Vec::new();
    for i in 0..5 {
        conn.execute(
            "INSERT INTO item (kind, fingerprint, volume_id, rel_path, name, format, size, mtime, added_at)
             VALUES ('manga', ?1, 1, ?2, ?3, 'folder', 1, 0, ?4)",
            (format!("fp{i}"), format!("m/{i}"), format!("作品{i}"), i),
        )
        .unwrap();
        ids.push(conn.last_insert_rowid());
    }
    (tmp, conn, ids)
}

fn entity(conn: &Connection, kind: &str, name: &str) -> i64 {
    catalog::create_entity(conn, "manga", kind, vec![NameInput { lang: Some("en".into()), value: name.into(), is_alias: false, is_auto: false }])
        .unwrap()
}

fn ids_of(conn: &Connection, q: &FilterQuery) -> Vec<i64> {
    let (sql, args) = filter::where_sql(conn, q).unwrap();
    let mut stmt = conn
        .prepare(&format!("SELECT i.id FROM item i LEFT JOIN item_video vi ON vi.item_id = i.id WHERE {sql} ORDER BY i.id"))
        .unwrap();
    stmt.query_map(rusqlite::params_from_iter(args), |r| r.get(0)).unwrap().map(Result::unwrap).collect()
}

#[test]
fn filter_modes_and_exclude() {
    let (_tmp, conn, ids) = setup();
    let (a1, a2, zh, full) = (entity(&conn, "author", "A1"), entity(&conn, "author", "A2"), entity(&conn, "language", "zh"), entity(&conn, "tag", "全彩"));
    // 0: A1 中文；1: A2 中文；2: A1；3: A1 中文 全彩；4: 什么都没有
    for (i, list) in [(0, vec![a1, zh]), (1, vec![a2, zh]), (2, vec![a1]), (3, vec![a1, zh, full])] {
        for e in list {
            catalog::link(&conn, ids[i], e, true).unwrap();
        }
    }
    let q = |include: Vec<i64>, exclude: Vec<i64>, mode: &str| FilterQuery {
        kind: "manga".into(),
        include,
        exclude,
        mode: mode.into(),
        ..Default::default()
    };
    // 全部满足：A1 且中文
    assert_eq!(ids_of(&conn, &q(vec![a1, zh], vec![], "all")), vec![ids[0], ids[3]]);
    // 同类任一：(A1 或 A2) 且中文
    assert_eq!(ids_of(&conn, &q(vec![a1, a2, zh], vec![], "kindAny")), vec![ids[0], ids[1], ids[3]]);
    // 全部满足下 A1 且 A2：没有
    assert!(ids_of(&conn, &q(vec![a1, a2], vec![], "all")).is_empty());
    // 排除全彩
    assert_eq!(ids_of(&conn, &q(vec![a1], vec![full], "all")), vec![ids[0], ids[2]]);
    assert_eq!(filter::count(&conn, &q(vec![], vec![], "all")).unwrap(), 5);
}

#[test]
fn collections_and_smart() {
    let (_tmp, conn, ids) = setup();
    let fav = collections::create(&conn, "manga", "最爱").unwrap();
    let later = collections::create(&conn, "manga", "待看").unwrap();
    assert_eq!(collections::add_items(&conn, &[fav], &ids[..3]).unwrap().len(), 3);
    assert_eq!(collections::add_items(&conn, &[fav], &ids[..1]).unwrap().len(), 0, "已经在里面的不重复加");
    assert_eq!(collections::of_item(&conn, ids[0]).unwrap(), vec![fav]);

    let tag = entity(&conn, "tag", "全彩");
    catalog::link(&conn, ids[4], tag, true).unwrap();
    let smart = collections::create_smart(
        &conn,
        "全彩的",
        &FilterQuery { kind: "manga".into(), include: vec![tag], mode: "all".into(), ..Default::default() },
    )
    .unwrap();

    let list = collections::list(&conn, "manga").unwrap();
    assert_eq!(list.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), vec!["最爱", "待看", "全彩的"]);
    assert_eq!(list[0].item_count, 3);
    assert_eq!(list[2].item_count, 1, "智能收藏夹的数量是筛出来的");
    assert!(list[2].smart);

    // 拖动排序：智能的排到最前面
    collections::reorder(
        &conn,
        &[
            collections::OrderKey { id: smart, smart: true },
            collections::OrderKey { id: later, smart: false },
            collections::OrderKey { id: fav, smart: false },
        ],
    )
    .unwrap();
    let names: Vec<String> = collections::list(&conn, "manga").unwrap().into_iter().map(|c| c.name).collect();
    assert_eq!(names, vec!["全彩的", "待看", "最爱"]);
    assert_eq!(collections::random_item(&conn, smart, true).unwrap(), Some(ids[4]));
    assert!(collections::list(&conn, "video").unwrap().is_empty(), "视频的收藏夹分开");
}

#[test]
fn batch_and_undo() {
    let (_tmp, conn, ids) = setup();
    let tag = entity(&conn, "tag", "全彩");
    let (zh, ja) = (entity(&conn, "language", "中文"), entity(&conn, "language", "日文"));
    catalog::link(&conn, ids[0], tag, true).unwrap();
    catalog::link(&conn, ids[0], ja, true).unwrap();

    // 加标签：第 0 部本来就有，只算新加的 2 部
    let r = batch::apply(&conn, &ids[..3], BatchOp::AddEntities { entity_ids: vec![tag] }).unwrap();
    assert_eq!(r.changed, 2);
    assert_eq!(catalog::get_entity(&conn, tag).unwrap().item_count, 3);
    assert!(batch::pending(&conn).is_some());
    batch::undo(&conn).unwrap();
    assert_eq!(catalog::get_entity(&conn, tag).unwrap().item_count, 1, "撤销后只剩原本那一部");
    assert_eq!(batch::undo(&conn).unwrap(), None, "只能撤销一次");

    // 设语言：原本的日文换成中文；撤销后换回来
    batch::apply(&conn, &ids[..2], BatchOp::SetLanguage { entity_id: zh }).unwrap();
    assert_eq!(catalog::get_entity(&conn, ja).unwrap().item_count, 0);
    assert_eq!(catalog::get_entity(&conn, zh).unwrap().item_count, 2);
    batch::undo(&conn).unwrap();
    assert_eq!(catalog::get_entity(&conn, ja).unwrap().item_count, 1);
    assert_eq!(catalog::get_entity(&conn, zh).unwrap().item_count, 0);

    // 从库里移除：看不到了（筛选、标签数量都不算），撤销后回来
    batch::apply(&conn, &ids[..1], BatchOp::Hide).unwrap();
    let all = FilterQuery { kind: "manga".into(), mode: "all".into(), ..Default::default() };
    assert_eq!(filter::count(&conn, &all).unwrap(), 4);
    assert_eq!(catalog::get_entity(&conn, tag).unwrap().item_count, 0);
    batch::undo(&conn).unwrap();
    assert_eq!(filter::count(&conn, &all).unwrap(), 5);

    // 加入收藏夹也能撤销
    let fav = collections::create(&conn, "manga", "最爱").unwrap();
    batch::apply(&conn, &ids, BatchOp::AddToCollections { collection_ids: vec![fav] }).unwrap();
    assert_eq!(collections::list(&conn, "manga").unwrap()[0].item_count, 5);
    batch::undo(&conn).unwrap();
    assert_eq!(collections::list(&conn, "manga").unwrap()[0].item_count, 0);
}

#[test]
fn missing_items_leave_lists_and_come_back() {
    let (_tmp, conn, ids) = setup();
    let all = FilterQuery { kind: "manga".into(), mode: "all".into(), ..Default::default() };
    assert_eq!(filter::count(&conn, &all).unwrap(), 5);
    // 扫描时找不到 → 列表不显示（不删）
    conn.execute("UPDATE item SET missing_since = 1 WHERE id = ?1", [ids[0]]).unwrap();
    assert_eq!(filter::count(&conn, &all).unwrap(), 4);
    assert!(!ids_of(&conn, &all).contains(&ids[0]));
    // 之后扫到同一个文件（scan.rs 把 missing_since 清掉）→ 回来
    conn.execute("UPDATE item SET missing_since = NULL WHERE id = ?1", [ids[0]]).unwrap();
    assert_eq!(filter::count(&conn, &all).unwrap(), 5);
}
