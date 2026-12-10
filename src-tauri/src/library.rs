//! 媒体库的「硬盘 + 目录」这一层（数据库操作）：
//! - 哪些硬盘现在接着、接在哪个盘符（[`refresh_mounts`]）
//! - 加一个目录进媒体库（[`add_dir`]）
//! - 扫描一个目录之前，找出它现在的完整路径（[`scan_target`]）
//!
//! 「现在接着的硬盘」用 `Mounts`（volume id → 现在的根目录）表示。
//! 只要 volume 在 Mounts 里就是在线，不在就是离线 —— 离线时数据库、缩略图照样能用。

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension};

use crate::error::{msg, now_s, AppResult};
use crate::volume::{self, VolumeInfo};

/// volume id → 现在的根目录（`E:\`）
pub type Mounts = HashMap<i64, PathBuf>;

/// 重新看一次哪些硬盘接着。认得的硬盘顺便更新「上次在哪个盘符、什么时候见过」。
pub fn refresh_mounts(conn: &Connection) -> AppResult<Mounts> {
    let mounted = volume::mounted();
    let mut stmt = conn.prepare("SELECT id, key, last_mount_path FROM volume")?;
    let known: Vec<(i64, String, String)> =
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?;
    let now = now_s();
    let mut mounts = Mounts::new();
    for (id, key, last_path) in known {
        // 盘符里找得到同一个 key = 接着（可能换了盘符）
        let found = mounted.iter().find(|v| v.key == key).map(|v| v.root.clone()).or_else(|| {
            // UNC 路径的 NAS 不会出现在盘符列表里：直接问上次的路径还在不在、是不是同一个共享
            (key.starts_with("unc:") && Path::new(&last_path).is_dir())
                .then(|| volume::identify(Path::new(&last_path)))
                .flatten()
                .filter(|v| v.key == key)
                .map(|v| v.root)
        });
        if let Some(root) = found {
            conn.execute(
                "UPDATE volume SET last_mount_path = ?1, last_seen_at = ?2 WHERE id = ?3",
                (root.to_string_lossy(), now, id),
            )?;
            mounts.insert(id, root);
        }
    }
    Ok(mounts)
}

/// 找到或新建一个 volume。已经有的不改名字（以后用户可以自己改成「HDD-01」）
pub fn upsert_volume(conn: &Connection, info: &VolumeInfo) -> AppResult<i64> {
    Ok(conn.query_row(
        "INSERT INTO volume (key, label, last_mount_path, last_seen_at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (key) DO UPDATE SET last_mount_path = excluded.last_mount_path, last_seen_at = excluded.last_seen_at
         RETURNING id",
        (&info.key, &info.label, info.root.to_string_lossy(), now_s()),
        |r| r.get(0),
    )?)
}

/// 把一个文件夹加进媒体库，回传目录 id。同一个文件夹加第二次回传原来那个。
pub fn add_dir(conn: &Connection, path: &Path, kind: &str) -> AppResult<i64> {
    if kind != "manga" && kind != "video" {
        return Err(msg("类型只能是漫画或视频"));
    }
    if !path.is_dir() {
        return Err(msg(format!("找不到文件夹 {}", path.display())));
    }
    let (info, rel) = volume::locate(path).ok_or_else(|| msg(format!("认不出 {} 在哪块硬盘上", path.display())))?;
    let volume_id = upsert_volume(conn, &info)?;
    if let Some((id, old_kind)) = conn
        .query_row(
            "SELECT id, kind FROM library_dir WHERE volume_id = ?1 AND rel_path = ?2",
            (volume_id, &rel),
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)),
        )
        .optional()?
    {
        if old_kind != kind {
            return Err(msg("这个文件夹已经以另一种类型加过了"));
        }
        return Ok(id);
    }
    conn.execute(
        "INSERT INTO library_dir (volume_id, rel_path, kind, added_at) VALUES (?1, ?2, ?3, ?4)",
        (volume_id, &rel, kind, now_s()),
    )?;
    Ok(conn.last_insert_rowid())
}

/// 要扫描的目录，路径已经换算成现在的盘符
#[derive(Debug, Clone)]
pub struct ScanTarget {
    pub dir_id: i64,
    pub volume_id: i64,
    /// 目录相对硬盘根目录（/ 分隔，空字符串 = 整个硬盘）
    pub dir_rel: String,
    /// 目录现在的完整路径
    pub root: PathBuf,
    pub kind: String,
}

pub fn scan_target(conn: &Connection, dir_id: i64, mounts: &Mounts) -> AppResult<ScanTarget> {
    let (volume_id, dir_rel, kind, label): (i64, String, String, String) = conn
        .query_row(
            "SELECT d.volume_id, d.rel_path, d.kind, v.label FROM library_dir d JOIN volume v ON v.id = d.volume_id WHERE d.id = ?1",
            [dir_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?
        .ok_or_else(|| msg("找不到这个目录"))?;
    let mount = mounts.get(&volume_id).ok_or_else(|| msg(format!("请接上「{label}」再扫描")))?;
    Ok(ScanTarget { dir_id, volume_id, root: volume::join(mount, &dir_rel), dir_rel, kind })
}

/// 目录底下的相对路径 → 硬盘底下的相对路径
pub fn volume_rel(dir_rel: &str, rel_in_dir: &str) -> String {
    match (dir_rel.is_empty(), rel_in_dir.is_empty()) {
        (true, _) => rel_in_dir.to_owned(),
        (false, true) => dir_rel.to_owned(),
        (false, false) => format!("{dir_rel}/{rel_in_dir}"),
    }
}
