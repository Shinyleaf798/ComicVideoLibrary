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
    Ok(conn)
}

/// 依序执行的建表脚本。`PRAGMA user_version` 记着已经跑到第几个，
/// 以后要改表就在后面**加一个新的**，不要改已经发出去的旧脚本。
///
/// M0 只有最小的几张表；作者 / 标签 / 四语言名称 / 时间标记等在 M1 之后加。
/// 现在用 `library_dir`（加进来的文件夹）代替交接说明里的 `volume`（整块硬盘），
/// 认硬盘序号、搬家后重新关联是 M1 的工作。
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
];

pub fn migrate(conn: &mut Connection) -> rusqlite::Result<()> {
    let done: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    for (index, sql) in MIGRATIONS.iter().enumerate().skip(done as usize) {
        // 一个脚本连同版本号在同一个交易里：要嘛整个成功，要嘛什么都没变
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", (index + 1) as i64)?;
        tx.commit()?;
    }
    Ok(())
}
