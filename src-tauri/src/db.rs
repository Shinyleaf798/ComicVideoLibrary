//! SQLite：开连接、建表（迁移）。
//!
//! **每次要用就开一个新连接**，不共用一个 `Mutex<Connection>`：
//! 扫描线程写数据库的同时，界面照样可以查（WAL 模式允许一边写一边读），
//! 不会因为扫描拿着锁，整个界面卡住。SQLite 开连接只要几十微秒。

use std::path::Path;
use std::time::Duration;

use rusqlite::Connection;

pub fn open(path: &Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open(path)?;
    // 另一个连接正在写时，最多等 5 秒，而不是马上报「database is locked」
    conn.busy_timeout(Duration::from_secs(5))?;
    // journal_mode 会回传一行结果，所以要用 _and_check 版本
    conn.pragma_update_and_check(None, "journal_mode", "WAL", |row| row.get::<_, String>(0))?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    // 简短标题（设置「标题样式：简短」时，列表的标题经过它）
    conn.create_scalar_function(
        "short_title",
        1,
        rusqlite::functions::FunctionFlags::SQLITE_UTF8 | rusqlite::functions::FunctionFlags::SQLITE_DETERMINISTIC,
        |ctx| Ok(ctx.get::<Option<String>>(0)?.map(|t| crate::catalog::short_title(&t))),
    )?;
    Ok(conn)
}

/// 依序执行的建表脚本。`PRAGMA user_version` 记着已经跑到第几个，
/// 以后要改表就在后面**加一个新的**，不要改已经发出去的旧脚本。
const MIGRATIONS: &[&str] = &[
    // 1：M0 骨架
    r#"
    CREATE TABLE library_dir (
        id           INTEGER PRIMARY KEY,
        path         TEXT NOT NULL UNIQUE,      -- 绝对路径，例如 E:\Seed\nhentai漫画
        kind         TEXT NOT NULL CHECK (kind IN ('manga', 'video')),
        added_at     INTEGER NOT NULL,
        last_scan_at INTEGER
    );

    CREATE TABLE item (
        id             INTEGER PRIMARY KEY,
        kind           TEXT NOT NULL CHECK (kind IN ('manga', 'video')),
        dir_id         INTEGER NOT NULL REFERENCES library_dir(id) ON DELETE CASCADE,
        rel_path       TEXT NOT NULL,           -- 相对 library_dir.path，用 / 分隔
        format         TEXT NOT NULL,           -- folder / zip / cbz / mp4 / mkv …
        size           INTEGER NOT NULL,        -- 字节；图片文件夹是所有页面加起来
        fingerprint    TEXT NOT NULL,           -- 见 fingerprint.rs
        title          TEXT NOT NULL,           -- M4 会改成 item_title 四语言
        has_thumb      INTEGER NOT NULL DEFAULT 0,
        added_at       INTEGER NOT NULL,
        last_opened_at INTEGER,
        open_count     INTEGER NOT NULL DEFAULT 0,
        UNIQUE (dir_id, rel_path)
    );
    CREATE INDEX item_kind_added ON item(kind, added_at DESC);
    CREATE INDEX item_fingerprint ON item(fingerprint);

    CREATE TABLE item_manga (
        item_id    INTEGER PRIMARY KEY REFERENCES item(id) ON DELETE CASCADE,
        page_count INTEGER NOT NULL,
        read_page  INTEGER NOT NULL DEFAULT 0
    );

    CREATE TABLE item_video (
        item_id         INTEGER PRIMARY KEY REFERENCES item(id) ON DELETE CASCADE,
        duration_s      REAL,
        width           INTEGER,
        height          INTEGER,
        codec           TEXT,
        playable_inline INTEGER NOT NULL DEFAULT 1,  -- 内置播放器放得了吗（MKV/HEVC 放不了）
        watched_s       REAL NOT NULL DEFAULT 0
    );

    CREATE TABLE setting (
        key        TEXT PRIMARY KEY,
        value_json TEXT NOT NULL
    );
    "#,
    // 2：M1 完整的数据模型（交接说明第 5 节）。
    // M0 的数据只是测试用的，所以直接删掉旧表重建；缩略图按指纹命名，重新扫描时会直接沿用。
    r#"
    DROP TABLE IF EXISTS item_video;
    DROP TABLE IF EXISTS item_manga;
    DROP TABLE IF EXISTS item;
    DROP TABLE IF EXISTS library_dir;

    -- 一块硬盘或一个 NAS 共享。key 认的是硬盘本身（见 volume.rs），不是盘符：
    -- 同一块 HDD 今天是 E:、明天变成 F:，还是同一个 volume
    CREATE TABLE volume (
        id              INTEGER PRIMARY KEY,
        key             TEXT NOT NULL UNIQUE,   -- serial:NTFS-1A2B3C4D 或 unc:\\nas\share\
        label           TEXT NOT NULL,          -- 显示用的名字（HDD-01）
        last_mount_path TEXT NOT NULL,          -- 上次接上时的根目录，例如 E:\
        last_seen_at    INTEGER NOT NULL
    );

    -- 加进媒体库的文件夹（扫描的单位）
    CREATE TABLE library_dir (
        id           INTEGER PRIMARY KEY,
        volume_id    INTEGER NOT NULL REFERENCES volume(id) ON DELETE CASCADE,
        rel_path     TEXT NOT NULL,             -- 相对硬盘根目录，用 / 分隔；空字符串 = 整个硬盘
        kind         TEXT NOT NULL CHECK (kind IN ('manga', 'video')),
        added_at     INTEGER NOT NULL,
        last_scan_at INTEGER,
        UNIQUE (volume_id, rel_path)
    );

    -- 一本漫画或一个视频。身份是 fingerprint，不是路径：搬家后改 volume_id / rel_path，id 不变，
    -- 标签、进度、收藏全都跟着走
    CREATE TABLE item (
        id             INTEGER PRIMARY KEY,
        kind           TEXT NOT NULL CHECK (kind IN ('manga', 'video')),
        fingerprint    TEXT NOT NULL,
        volume_id      INTEGER NOT NULL REFERENCES volume(id),
        rel_path       TEXT NOT NULL,           -- 相对硬盘根目录，用 / 分隔
        name           TEXT NOT NULL,           -- 文件名（不含扩展名）或文件夹名；没有标题时拿来显示
        format         TEXT NOT NULL,           -- folder / zip / cbz / mp4 / mkv …
        size           INTEGER NOT NULL,
        mtime          INTEGER NOT NULL,        -- 修改时间（秒）；和 size 一起判断「有没有变」
        has_thumb      INTEGER NOT NULL DEFAULT 0,
        added_at       INTEGER NOT NULL,
        last_opened_at INTEGER,
        open_count     INTEGER NOT NULL DEFAULT 0,
        rating         INTEGER CHECK (rating BETWEEN 1 AND 5),
        missing_since  INTEGER,                 -- 扫描时找不到文件的时间；找回来就清空。不删记录，标签不丢
        UNIQUE (volume_id, rel_path)
    );
    CREATE INDEX item_kind_added ON item(kind, added_at DESC);
    CREATE INDEX item_fingerprint ON item(fingerprint);

    CREATE TABLE item_manga (
        item_id    INTEGER PRIMARY KEY REFERENCES item(id) ON DELETE CASCADE,
        page_count INTEGER NOT NULL,
        read_page  INTEGER NOT NULL DEFAULT 0,
        direction  TEXT NOT NULL DEFAULT 'rtl' CHECK (direction IN ('rtl', 'ltr'))
    );

    CREATE TABLE item_video (
        item_id         INTEGER PRIMARY KEY REFERENCES item(id) ON DELETE CASCADE,
        duration_s      REAL,
        width           INTEGER,
        height          INTEGER,
        codec           TEXT,
        playable_inline INTEGER NOT NULL DEFAULT 1,
        watched_s       REAL NOT NULL DEFAULT 0
    );

    -- 作品标题，四种语言各一条。ja-Latn = 罗马字
    CREATE TABLE item_title (
        id         INTEGER PRIMARY KEY,
        item_id    INTEGER NOT NULL REFERENCES item(id) ON DELETE CASCADE,
        lang       TEXT NOT NULL CHECK (lang IN ('zh', 'ja', 'en', 'ja-Latn')),
        value      TEXT NOT NULL,
        value_norm TEXT NOT NULL,               -- 统一写法后的搜索键（M4 的规则）
        is_auto    INTEGER NOT NULL DEFAULT 0,  -- 1 = 自动生成（罗马字）；用户改过就是 0，重新生成时不覆盖
        UNIQUE (item_id, lang)
    );

    -- 作者、系列、角色、标签、演员、语言、分类、来源网站
    CREATE TABLE entity (
        id   INTEGER PRIMARY KEY,
        kind TEXT NOT NULL CHECK (kind IN ('author', 'series', 'character', 'tag', 'actor', 'language', 'category', 'site'))
    );
    CREATE INDEX entity_kind ON entity(kind);

    -- 实体的名称：四种语言 + 任意个别名（is_alias = 1 时 lang 可以是空的）
    CREATE TABLE entity_name (
        id         INTEGER PRIMARY KEY,
        entity_id  INTEGER NOT NULL REFERENCES entity(id) ON DELETE CASCADE,
        lang       TEXT CHECK (lang IN ('zh', 'ja', 'en', 'ja-Latn')),
        value      TEXT NOT NULL,
        value_norm TEXT NOT NULL,
        is_auto    INTEGER NOT NULL DEFAULT 0,
        is_alias   INTEGER NOT NULL DEFAULT 0
    );
    CREATE INDEX entity_name_entity ON entity_name(entity_id);
    CREATE INDEX entity_name_norm ON entity_name(value_norm);

    CREATE TABLE item_entity (
        item_id   INTEGER NOT NULL REFERENCES item(id) ON DELETE CASCADE,
        entity_id INTEGER NOT NULL REFERENCES entity(id) ON DELETE CASCADE,
        PRIMARY KEY (item_id, entity_id)
    ) WITHOUT ROWID;
    CREATE INDEX item_entity_entity ON item_entity(entity_id);

    -- 来源与编号：nhentai #123456、视频番号 ABC-123 …（网站本身是 kind = site 的实体）
    CREATE TABLE source (
        id             INTEGER PRIMARY KEY,
        item_id        INTEGER NOT NULL REFERENCES item(id) ON DELETE CASCADE,
        site_entity_id INTEGER REFERENCES entity(id),
        external_id    TEXT NOT NULL,
        url            TEXT,
        downloaded_at  INTEGER
    );
    CREATE INDEX source_item ON source(item_id);
    CREATE INDEX source_site_id ON source(site_entity_id, external_id);  -- 同网站同编号 = 可能重复

    -- 视频时间标记：end_s 为空 = 单点，有值 = 片段
    CREATE TABLE marker (
        id         INTEGER PRIMARY KEY,
        item_id    INTEGER NOT NULL REFERENCES item(id) ON DELETE CASCADE,
        start_s    REAL NOT NULL,
        end_s      REAL,
        label      TEXT NOT NULL DEFAULT '',
        thumb_path TEXT,
        created_at INTEGER NOT NULL,
        CHECK (end_s IS NULL OR end_s > start_s)
    );
    CREATE INDEX marker_item ON marker(item_id, start_s);

    -- 收藏夹（漫画和视频分开）
    CREATE TABLE collection (
        id         INTEGER PRIMARY KEY,
        kind       TEXT NOT NULL CHECK (kind IN ('manga', 'video')),
        name       TEXT NOT NULL,
        position   INTEGER NOT NULL,
        created_at INTEGER NOT NULL
    );
    CREATE TABLE collection_item (
        collection_id INTEGER NOT NULL REFERENCES collection(id) ON DELETE CASCADE,
        item_id       INTEGER NOT NULL REFERENCES item(id) ON DELETE CASCADE,
        position      INTEGER NOT NULL,
        added_at      INTEGER NOT NULL,
        PRIMARY KEY (collection_id, item_id)
    ) WITHOUT ROWID;

    -- 智能收藏夹：存的是筛选条件，不是作品列表
    CREATE TABLE smart_collection (
        id         INTEGER PRIMARY KEY,
        kind       TEXT NOT NULL CHECK (kind IN ('manga', 'video')),
        name       TEXT NOT NULL,
        query_json TEXT NOT NULL,
        position   INTEGER NOT NULL
    );

    -- 用户标成「不是重复」的一对（小的 id 放前面，同一对只存一次）
    CREATE TABLE dup_dismissed (
        item_a INTEGER NOT NULL REFERENCES item(id) ON DELETE CASCADE,
        item_b INTEGER NOT NULL REFERENCES item(id) ON DELETE CASCADE,
        PRIMARY KEY (item_a, item_b),
        CHECK (item_a < item_b)
    ) WITHOUT ROWID;

    -- 名称全文搜索：作品标题和实体名称放在同一张 FTS5 表里。
    -- trigram 分词 = 任意连续 3 个字都能搜到，中文日文不用另外分词。
    -- rowid 规则：作品标题用 item_title.id，实体名称用 -entity_name.id（负数），两边不会撞号
    CREATE VIRTUAL TABLE name_fts USING fts5(
        owner_kind UNINDEXED,   -- 'item' 或 'entity'
        owner_id UNINDEXED,     -- item.id 或 entity.id
        value_norm,
        tokenize = 'trigram'
    );

    CREATE TRIGGER item_title_ai AFTER INSERT ON item_title BEGIN
        INSERT INTO name_fts (rowid, owner_kind, owner_id, value_norm) VALUES (new.id, 'item', new.item_id, new.value_norm);
    END;
    CREATE TRIGGER item_title_au AFTER UPDATE ON item_title BEGIN
        UPDATE name_fts SET owner_id = new.item_id, value_norm = new.value_norm WHERE rowid = old.id;
    END;
    CREATE TRIGGER item_title_ad AFTER DELETE ON item_title BEGIN
        DELETE FROM name_fts WHERE rowid = old.id;
    END;

    CREATE TRIGGER entity_name_ai AFTER INSERT ON entity_name BEGIN
        INSERT INTO name_fts (rowid, owner_kind, owner_id, value_norm) VALUES (-new.id, 'entity', new.entity_id, new.value_norm);
    END;
    CREATE TRIGGER entity_name_au AFTER UPDATE ON entity_name BEGIN
        UPDATE name_fts SET owner_id = new.entity_id, value_norm = new.value_norm WHERE rowid = -old.id;
    END;
    CREATE TRIGGER entity_name_ad AFTER DELETE ON entity_name BEGIN
        DELETE FROM name_fts WHERE rowid = -old.id;
    END;
    "#,
    // 3：阅读方向改成「空的 = 跟着阅读器设置里的默认方向」（默认改成左→右）。
    // 以前每部都被写死成 rtl，这里全部清空；以后只有用户在阅读器里切换过的才会各自记住。
    // SQLite 不能直接改栏位的默认值，所以建一张新表、搬资料、换名字。
    r#"
    CREATE TABLE item_manga_new (
        item_id    INTEGER PRIMARY KEY REFERENCES item(id) ON DELETE CASCADE,
        page_count INTEGER NOT NULL,
        read_page  INTEGER NOT NULL DEFAULT 0,
        direction  TEXT CHECK (direction IN ('rtl', 'ltr'))   -- NULL = 跟着默认方向
    );
    INSERT INTO item_manga_new (item_id, page_count, read_page)
        SELECT item_id, page_count, read_page FROM item_manga;
    DROP TABLE item_manga;
    ALTER TABLE item_manga_new RENAME TO item_manga;
    "#,
    // 4：文件名的搜索键（统一写法，见 names.rs）。作品还没有标题时，文件名就是唯一能搜的名称。
    // 统一写法要用 Rust 算，所以这里只加栏位；旧资料在开软件时由 catalog::backfill_name_norm 补上
    r#"
    ALTER TABLE item ADD COLUMN name_norm TEXT;
    "#,
    // 5：标签分成漫画、视频各一份（用户决定，2026-12-10：两个区完全分开）。
    // 旧资料：只连着视频的 → video，其他 → manga；演员没连任何作品的也算 video。
    // 同时连着漫画和视频的，开软件时由 catalog::split_mixed_scopes 拆成两个
    r#"
    ALTER TABLE entity ADD COLUMN scope TEXT NOT NULL DEFAULT 'manga' CHECK (scope IN ('manga', 'video'));
    UPDATE entity SET scope = 'video'
     WHERE id IN (SELECT ie.entity_id FROM item_entity ie JOIN item i ON i.id = ie.item_id WHERE i.kind = 'video')
       AND id NOT IN (SELECT ie.entity_id FROM item_entity ie JOIN item i ON i.id = ie.item_id WHERE i.kind = 'manga');
    UPDATE entity SET scope = 'video' WHERE kind = 'actor' AND id NOT IN (SELECT entity_id FROM item_entity);
    CREATE INDEX entity_scope_kind ON entity(scope, kind);
    "#,
    // 6：M5 —「从库里移除（不删文件）」= 藏起来。不能真的删掉那一条：下次扫描又会把它加回来。
    // 藏起来的作品所有列表、搜索、筛选都看不到；批量编辑的 Ctrl+Z 可以拿回来
    r#"
    ALTER TABLE item ADD COLUMN hidden INTEGER NOT NULL DEFAULT 0;
    "#,
    // 7：新种类「作品」（parody：出自哪部动漫 / 游戏，例如 FGO），和「系列」（同一部作品分好几集）分开
    // （用户决定，2026-12-10）。种类有 CHECK 限定，SQLite 改不了，只能照官方做法重建 entity 表。
    // 旧资料：连着「动漫系列/…」底下作品的「系列」，其实是作品 → 改成 parody
    r#"
    -- @foreign_keys_off
    CREATE TABLE entity_new (
        id    INTEGER PRIMARY KEY,
        kind  TEXT NOT NULL CHECK (kind IN ('author', 'parody', 'series', 'character', 'tag', 'actor', 'language', 'category', 'site')),
        scope TEXT NOT NULL DEFAULT 'manga' CHECK (scope IN ('manga', 'video'))
    );
    INSERT INTO entity_new (id, kind, scope) SELECT id, kind, scope FROM entity;
    DROP TABLE entity;
    ALTER TABLE entity_new RENAME TO entity;
    CREATE INDEX entity_kind ON entity(kind);
    CREATE INDEX entity_scope_kind ON entity(scope, kind);
    UPDATE entity SET kind = 'parody'
     WHERE kind = 'series'
       AND id IN (SELECT ie.entity_id FROM item_entity ie JOIN item i ON i.id = ie.item_id
                  WHERE i.rel_path LIKE '动漫系列/%' OR i.rel_path LIKE '%/动漫系列/%');
    "#,
    // 8：记下每个来源什么时候抓过资料、上次失败的原因（首页「还没抓到资料的」要用）。
    // 以前抓成功的没有记录：抓资料一定会写日文标题（原本是空的话），所以有日文标题的就当成抓过了
    r#"
    ALTER TABLE source ADD COLUMN fetched_at INTEGER;
    ALTER TABLE source ADD COLUMN fetch_error TEXT;
    UPDATE source SET fetched_at = CAST(strftime('%s', 'now') AS INTEGER)
     WHERE item_id IN (SELECT item_id FROM item_title WHERE lang = 'ja');
    "#,
    // 9：标题的「完整写法」（网站上带括号的那种：[社团 (作者)] 标题 [中国翻訳] [DL版]），另外存一栏 full。
    // 第 10 版改掉了这个做法，full 这一栏已经不用（SQLite 删栏位很麻烦，就留着）
    r#"
    ALTER TABLE item_title ADD COLUMN full TEXT;
    "#,
    // 10：标题直接用完整写法，不再拆成简短 + 完整（用户决定，2026-12-11）。
    // 第 9 版存了完整写法的，换回 value；搜索键（value_norm）原本就包含完整写法，不用重算
    r#"
    UPDATE item_title SET value = full WHERE full IS NOT NULL AND trim(full) <> '';
    UPDATE item_title SET full = NULL;
    "#,
    r#"
    -- 11：作品顶部的标题：抓过资料的直接用网站上的第一个（英文大标题，存在 ja-Latn），
    -- 不照「名称显示顺序」挑。title_lang 是 NULL 就照顺序
    ALTER TABLE item ADD COLUMN title_lang TEXT;
    UPDATE item SET title_lang = 'ja-Latn'
     WHERE id IN (SELECT t.item_id FROM item_title t JOIN source s ON s.item_id = t.item_id
                   WHERE t.lang = 'ja-Latn' AND t.is_auto = 0 AND s.fetched_at IS NOT NULL);
    "#,
    // 12：大标题改成照设置的「大标题语言」挑（names.titleLang，默认罗马字），不再每部各记一个；
    // title_lang 这一栏就不用了（留着）
    r#"
    UPDATE item SET title_lang = NULL;
    "#,
    // 13：新种类「社团」（group：同人社团，例如 絵援隊），和「作者」（画师本人）分开（用户决定，2026-12-11）。
    // 以前 nhentai 的 group 也填进作者；种类有 CHECK 限定，照第 7 版的做法重建 entity 表
    r#"
    -- @foreign_keys_off
    CREATE TABLE entity_new (
        id    INTEGER PRIMARY KEY,
        kind  TEXT NOT NULL CHECK (kind IN ('author', 'group', 'parody', 'series', 'character', 'tag', 'actor', 'language', 'category', 'site')),
        scope TEXT NOT NULL DEFAULT 'manga' CHECK (scope IN ('manga', 'video'))
    );
    INSERT INTO entity_new (id, kind, scope) SELECT id, kind, scope FROM entity;
    DROP TABLE entity;
    ALTER TABLE entity_new RENAME TO entity;
    CREATE INDEX entity_kind ON entity(kind);
    CREATE INDEX entity_scope_kind ON entity(scope, kind);
    "#,
];

/// 脚本里有这一行 = 要重建一张被别的表引用的表：执行期间关掉外键检查（SQLite 官方的改表做法），
/// 不然 DROP 旧表时会把引用它的资料一起删掉。做完再打开、检查一次外键都还对得上
const FOREIGN_KEYS_OFF: &str = "-- @foreign_keys_off";

pub fn migrate(conn: &mut Connection) -> rusqlite::Result<()> {
    migrate_to(conn, MIGRATIONS.len())
}

/// 只升级到第 `target` 版（测试用：做出「旧版的资料库」来测升级）
pub fn migrate_to(conn: &mut Connection, target: usize) -> rusqlite::Result<()> {
    let done: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    for (index, sql) in MIGRATIONS.iter().enumerate().take(target).skip(done as usize) {
        // foreign_keys 只能在交易外面切换
        let fk_off = sql.contains(FOREIGN_KEYS_OFF);
        if fk_off {
            conn.pragma_update(None, "foreign_keys", "OFF")?;
        }
        // 一个脚本连同版本号在同一个交易里：要嘛整个成功，要嘛什么都没变
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        if fk_off {
            // 重建完检查：有对不上的外键就整个放弃（交易不提交，资料保持原样）
            let broken: i64 = tx.query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |r| r.get(0))?;
            if broken > 0 {
                return Err(rusqlite::Error::SqliteFailure(
                    rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CONSTRAINT),
                    Some(format!("第 {} 版资料库升级后有 {broken} 个外键对不上", index + 1)),
                ));
            }
        }
        tx.pragma_update(None, "user_version", (index + 1) as i64)?;
        tx.commit()?;
        if fk_off {
            conn.pragma_update(None, "foreign_keys", "ON")?;
        }
    }
    Ok(())
}
