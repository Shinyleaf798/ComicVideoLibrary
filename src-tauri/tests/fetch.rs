//! 按编号抓资料（M6）的规则测试：用一段假的 nhentai 回应，不连网。

use mylibrary_lib::catalog::{self, NameInput, Title};
use mylibrary_lib::fetch::{self, FetchPrefs};
use mylibrary_lib::sources;
use rusqlite::Connection;

const SAMPLE: &str = r#"{
  "id": 401909, "num_pages": 28,
  "title": {"english": "[Emori Uki] Fugou Ichizoku no Muko Ch. 1 [Chinese]",
            "japanese": "[江森うき] 富豪一族のムコ 第1話 (COMIC クリベロン DUMA) [中国翻訳]",
            "pretty": "Fugou Ichizoku no Muko Ch. 1"},
  "tags": [
    {"type": "artist", "name": "emori uki"},
    {"type": "group", "name": "emori uki"},
    {"type": "group", "name": "some circle"},
    {"type": "parody", "name": "original"},
    {"type": "character", "name": "kana arima"},
    {"type": "tag", "name": "netorare"},
    {"type": "tag", "name": "big breasts"},
    {"type": "tag", "name": "weird new tag"},
    {"type": "tag", "name": "sole female"},
    {"type": "language", "name": "chinese"},
    {"type": "category", "name": "manga"}
  ]
}"#;

fn setup() -> (tempfile::TempDir, Connection, i64) {
    let tmp = tempfile::tempdir().unwrap();
    let mut conn = mylibrary_lib::db::open(&tmp.path().join("library.db")).unwrap();
    mylibrary_lib::db::migrate(&mut conn).unwrap();
    conn.execute("INSERT INTO volume (key, label, last_mount_path, last_seen_at) VALUES ('k', 'HDD', 'X:\', 0)", []).unwrap();
    conn.execute(
        "INSERT INTO item (kind, fingerprint, volume_id, rel_path, name, format, size, mtime, added_at)
         VALUES ('manga', 'fp', 1, 'a/#401909 富豪一族', '#401909 富豪一族', 'folder', 1, 0, 0)",
        [],
    )
    .unwrap();
    let id = conn.last_insert_rowid();
    (tmp, conn, id)
}

#[test]
fn proposal_rules() {
    let (_tmp, conn, item) = setup();
    // 已经有的：作者 emori uki（连着）、标签 NTR（没连，名称是中文的）、中文标题
    let author = catalog::create_entity(&conn, "manga", "author", vec![NameInput { lang: Some("ja-Latn".into()), value: "emori uki".into(), is_alias: false, is_auto: false }]).unwrap();
    catalog::link(&conn, item, author, true).unwrap();
    let ntr = catalog::create_entity(&conn, "manga", "tag", vec![NameInput { lang: Some("zh".into()), value: "NTR".into(), is_alias: false, is_auto: false }]).unwrap();
    catalog::save_item_titles(&conn, item, vec![Title { lang: "ja".into(), value: "富豪一族のムコ".into(), is_auto: false, ..Default::default() }]).unwrap();

    let gallery = fetch::parse_gallery(SAMPLE).unwrap();
    let p = fetch::propose(&conn, item, &gallery, &FetchPrefs::default()).unwrap();

    // 标题：日文现在有、不一样 → 冲突不勾；罗马字（自动生成的那个不算使用者填的）→ 勾
    let ja = p.titles.iter().find(|t| t.lang == "ja").unwrap();
    assert_eq!(ja.fetched, "[江森うき] 富豪一族のムコ 第1話 (COMIC クリベロン DUMA) [中国翻訳]", "照网站完整存");
    assert!(!ja.checked, "现在的标题是使用者的、不是简短版 → 冲突默认不覆盖");

    let find = |name: &str| p.entities.iter().find(|e| e.name == name);
    let by = |name: &str, kind: &str| p.entities.iter().find(|e| e.name == name && e.kind == kind);
    let e = by("emori uki", "author").unwrap();
    assert!(e.linked && !e.checked, "作者已经连着");
    assert!(by("emori uki", "group").is_some(), "社团和作者同名：另外列一个社团");
    assert_eq!(find("some circle").unwrap().kind, "group", "group 填进社团（和作者分开）");
    assert_eq!(find("original").unwrap().zh.as_deref(), Some("原创"));
    assert_eq!(find("original").unwrap().kind, "parody");
    assert_eq!(find("netorare").unwrap().existing.as_ref().map(|x| x.id), Some(ntr), "靠中文对照认出现有的 NTR");
    assert_eq!(find("big breasts").unwrap().zh.as_deref(), Some("巨乳"));
    assert!(find("sole female").unwrap().skipped, "预设跳过清单");
    assert!(!find("sole female").unwrap().checked);
    assert!(find("chinese").is_none() && find("manga").is_none(), "语言、分类不要");

    // 照默认勾的套用
    fetch::auto_apply(&conn, &p).unwrap();
    let tags: Vec<String> = catalog::item_entities(&conn, item).unwrap().iter().filter(|e| e.kind == "tag").map(|e| e.names[0].value.clone()).collect();
    assert!(tags.contains(&"NTR".to_owned()));
    assert!(!tags.iter().any(|t| t == "sole female"));
    // NTR 记住了 netorare：下次直接按英文名就认得
    assert_eq!(catalog::find_entity(&conn, "manga", "tag", "netorare").unwrap(), Some(ntr));
    // 日文标题没被覆盖
    let titles = catalog::item_titles(&conn, item).unwrap();
    assert_eq!(titles.iter().find(|t| t.lang == "ja").unwrap().value, "富豪一族のムコ");

    // 再抓一次：都已经有了，不会重复
    let again = fetch::propose(&conn, item, &gallery, &FetchPrefs::default()).unwrap();
    assert!(again.entities.iter().filter(|e| !e.skipped).all(|e| e.linked), "{:?}", again.entities.iter().filter(|e| !e.linked).map(|e| &e.name).collect::<Vec<_>>());
}

#[test]
fn sources_add_and_duplicates() {
    let (_tmp, conn, item) = setup();
    // 扫描时从名字认出的编号
    assert!(sources::ensure_from_name(&conn, item, "manga", "#401909 富豪一族").unwrap());
    assert!(!sources::ensure_from_name(&conn, item, "manga", "#401909 富豪一族").unwrap(), "不重复加");
    assert_eq!(sources::nhentai_id(&conn, item).unwrap().as_deref(), Some("401909"));
    // 另一部贴同一个编号 → 提示可能重复
    conn.execute(
        "INSERT INTO item (kind, fingerprint, volume_id, rel_path, name, format, size, mtime, added_at)
         VALUES ('manga', 'fp2', 1, 'b/x', 'x', 'folder', 1, 0, 0)",
        [],
    )
    .unwrap();
    let other = conn.last_insert_rowid();
    let parsed = sources::parse("https://nhentai.net/g/401909/", "manga").unwrap();
    let (_, dups) = sources::add(&conn, other, &parsed).unwrap();
    assert_eq!(dups, vec![item]);
    assert!(sources::add(&conn, other, &parsed).is_err(), "同一部不能加两次");
}

#[test]
fn pairs_with_folder_parody_and_suggests_merges() {
    let (_tmp, conn, item) = setup();
    // 从文件夹来的中文作品「葬送的福利连」，连在这部上
    let zh = catalog::create_entity(&conn, "manga", "parody", vec![NameInput { lang: Some("zh".into()), value: "葬送的福利连".into(), is_alias: false, is_auto: false }]).unwrap();
    catalog::link(&conn, item, zh, true).unwrap();
    let body = r#"{"id": 1, "title": {"english": "", "japanese": "", "pretty": ""},
        "tags": [{"type": "parody", "name": "sousou no frieren"}]}"#;
    let p = fetch::propose(&conn, item, &fetch::parse_gallery(body).unwrap(), &FetchPrefs::default()).unwrap();
    let e = &p.entities[0];
    assert_eq!(e.existing.as_ref().map(|x| x.id), Some(zh), "对不上名字，但这部只有这一个作品 → 当成同一个");
    fetch::auto_apply(&conn, &p).unwrap();
    assert_eq!(catalog::find_entity(&conn, "manga", "parody", "sousou no frieren").unwrap(), Some(zh), "英文名记进去了");
    assert_eq!(catalog::item_entities(&conn, item).unwrap().iter().filter(|e| e.kind == "parody").count(), 1, "没有多一个");

    // 已经重复的（以前抓的）：标签页会建议合并
    let en = catalog::create_entity(&conn, "manga", "parody", vec![NameInput { lang: Some("en".into()), value: "blue archive".into(), is_alias: false, is_auto: false }]).unwrap();
    let ba = catalog::create_entity(&conn, "manga", "parody", vec![NameInput { lang: Some("zh".into()), value: "碧蓝档案".into(), is_alias: false, is_auto: false }]).unwrap();
    catalog::link(&conn, item, en, true).unwrap();
    catalog::link(&conn, item, ba, true).unwrap();
    let s = catalog::merge_suggestions(&conn, "manga").unwrap();
    assert!(s.iter().any(|(keep, merge, _)| keep.id == ba && merge.id == en), "留中文的、英文的并进去");
}

#[test]
fn unfetched_filter_follows_status() {
    use mylibrary_lib::filter::{self, FilterQuery};
    let (_tmp, conn, item) = setup();
    let q = FilterQuery { kind: "manga".into(), mode: "all".into(), unfetched: true, ..Default::default() };
    assert_eq!(filter::count(&conn, &q).unwrap(), 1, "没有编号也算还没抓到");
    sources::ensure_from_name(&conn, item, "manga", "#401909 富豪一族").unwrap();
    assert!(sources::fetch_status(&conn, &[item]).unwrap()[0].fetched_at.is_none());
    sources::mark_fetch(&conn, item, Err("nhentai 回了错误 429")).unwrap();
    assert_eq!(filter::count(&conn, &q).unwrap(), 1);
    assert!(sources::fetch_status(&conn, &[item]).unwrap()[0].error.as_deref().unwrap().contains("429"));
    sources::mark_fetch(&conn, item, Ok(())).unwrap();
    assert_eq!(filter::count(&conn, &q).unwrap(), 0, "抓成功了就不算");
    assert!(sources::fetch_status(&conn, &[item]).unwrap()[0].error.is_none());
}

#[test]
fn titles_use_full_site_text() {
    let (_tmp, conn, item) = setup();
    // 以前抓过：存的是去掉括号的简短版
    catalog::save_item_titles(&conn, item, vec![Title { lang: "ja".into(), value: "僕以外インポの世界3 保険医編".into(), is_auto: false, ..Default::default() }]).unwrap();
    let body = r#"{"id": 399896, "tags": [], "title": {
        "english": "[Kaientai (Shuten Douji)] Boku Igai Inpo no Sekai 3 Hokeni Hen [Chinese] [Digital]",
        "japanese": "[絵援隊 (酒呑童子)] 僕以外インポの世界3 保険医編 [中国翻訳] [DL版]",
        "pretty": "Boku Igai Inpo no Sekai 3 Hokeni Hen"}}"#;
    let p = fetch::propose(&conn, item, &fetch::parse_gallery(body).unwrap(), &FetchPrefs::default()).unwrap();
    let ja = p.titles.iter().find(|t| t.lang == "ja").unwrap();
    assert_eq!(ja.fetched, "[絵援隊 (酒呑童子)] 僕以外インポの世界3 保険医編 [中国翻訳] [DL版]", "照网站完整存");
    assert!(ja.checked, "旧的简短版不算冲突，默认换成完整的");
    fetch::auto_apply(&conn, &p).unwrap();

    let titles = catalog::item_titles(&conn, item).unwrap();
    assert_eq!(titles.iter().find(|t| t.lang == "ja").unwrap().value, "[絵援隊 (酒呑童子)] 僕以外インポの世界3 保険医編 [中国翻訳] [DL版]");
    assert_eq!(
        titles.iter().find(|t| t.lang == "ja-Latn").unwrap().value,
        "[Kaientai (Shuten Douji)] Boku Igai Inpo no Sekai 3 Hokeni Hen [Chinese] [Digital]"
    );
    let shown: String = conn
        .query_row(&format!("SELECT {} FROM item i WHERE i.id = ?1", catalog::item_title_sql(&conn)), [item], |r| r.get(0))
        .unwrap();
    assert_eq!(shown, "[Kaientai (Shuten Douji)] Boku Igai Inpo no Sekai 3 Hokeni Hen [Chinese] [Digital]", "顶部用网站上的第一个标题");
    let r = mylibrary_lib::search::search(&conn, "DL版", "manga", 10).unwrap();
    assert_eq!(r.items.first().map(|h| h.id), Some(item), "括号里的也搜得到");

    // 使用者自己改过的（不是简短版）→ 冲突，不覆盖
    catalog::save_item_titles(&conn, item, vec![Title { lang: "ja".into(), value: "我自己取的名字".into(), is_auto: false, ..Default::default() }]).unwrap();
    let p = fetch::propose(&conn, item, &fetch::parse_gallery(body).unwrap(), &FetchPrefs::default()).unwrap();
    assert!(!p.titles.iter().find(|t| t.lang == "ja").unwrap().checked);
}

#[test]
fn short_title_and_chinese_from_english() {
    let en = "[Mimonel] Choumei Elf to Deshi no Jii Life | 長壽精靈和弟子的自慰直播♥ (Sousou no Frieren) [Chinese]";
    assert_eq!(catalog::short_title(en), "Choumei Elf to Deshi no Jii Life");
    assert_eq!(catalog::zh_from_english(en).as_deref(), Some("長壽精靈和弟子的自慰直播♥"));
    let ja = "[ミモネル] 長命エルフと弟子の自慰ライフ♥ (葬送のフリーレン) [中国翻訳]";
    assert_eq!(catalog::short_title(ja), "長命エルフと弟子の自慰ライフ♥");
    assert_eq!(catalog::zh_from_english("[Rocomani] Daisuki na Ryoubo-san [Chinese]"), None, "没有 | 就没有中文");
    assert_eq!(catalog::zh_from_english("A | B [Chinese]"), None, "| 后面不是中文");
}

#[test]
fn chinese_title_proposed_and_title_prefs_followed() {
    let (_tmp, conn, item) = setup();
    let body = r#"{"id": 481939, "tags": [], "title": {
        "english": "[Mimonel] Choumei Elf to Deshi no Jii Life | 長壽精靈和弟子的自慰直播♥ (Sousou no Frieren) [Chinese]",
        "japanese": "[ミモネル] 長命エルフと弟子の自慰ライフ♥ (葬送のフリーレン) [中国翻訳]",
        "pretty": "Choumei Elf to Deshi no Jii Life"}}"#;
    let p = fetch::propose(&conn, item, &fetch::parse_gallery(body).unwrap(), &FetchPrefs::default()).unwrap();
    let zh = p.titles.iter().find(|t| t.lang == "zh").expect("中文从 | 后面拿");
    assert_eq!(zh.fetched, "長壽精靈和弟子的自慰直播♥");
    assert!(zh.checked);
    fetch::auto_apply(&conn, &p).unwrap();

    let shown = |conn: &rusqlite::Connection| -> String {
        conn.query_row(&format!("SELECT {} FROM item i WHERE i.id = ?1", catalog::item_title_sql(conn)), [item], |r| r.get(0)).unwrap()
    };
    assert!(shown(&conn).starts_with("[Mimonel] Choumei Elf"), "默认：罗马字、完整");
    let set = |json: &str| {
        conn.execute("INSERT OR REPLACE INTO setting (key, value_json) VALUES ('names', ?1)", [json]).unwrap();
    };
    set(r#"{"order":["zh","ja","ja-Latn","en"],"titleLang":"ja","titleStyle":"short"}"#);
    assert_eq!(shown(&conn), "長命エルフと弟子の自慰ライフ♥");
    set(r#"{"order":["zh","ja","ja-Latn","en"],"titleLang":"zh","titleStyle":"full"}"#);
    assert_eq!(shown(&conn), "長壽精靈和弟子的自慰直播♥");
    set(r#"{"order":["zh","ja","ja-Latn","en"],"titleLang":"ja-Latn","titleStyle":"short"}"#);
    assert_eq!(shown(&conn), "Choumei Elf to Deshi no Jii Life");
    let ja = catalog::item_titles(&conn, item).unwrap().into_iter().find(|t| t.lang == "ja").unwrap();
    assert_eq!(ja.short, "長命エルフと弟子の自慰ライフ♥", "详情页的行也有简短写法");
}
