//! 收藏夹（交接说明「收藏夹」，设计稿 Collections / AddToCollection）。
//!
//! - 漫画、视频的收藏夹分开（`collection.kind`）
//! - 普通收藏夹：自己挑的作品（`collection_item`，position = 加进去的顺序）
//! - 智能收藏夹：存一组筛选条件（`smart_collection.query_json`），打开时重新筛，作品自动跟着变
//! - 两种放在同一个列表里，按 position 排；拖动排序时两种一起重新编号

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::error::{msg, now_s, AppResult};
use crate::filter::{self, FilterQuery};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CollectionInfo {
    pub id: i64,
    /// true = 智能收藏夹
    pub smart: bool,
    pub kind: String,
    pub name: String,
    pub item_count: i64,
    /// 前几部的 id（卡片上的小封面）
    pub cover_ids: Vec<i64>,
    /// 智能收藏夹的条件
    pub query: Option<FilterQuery>,
    pub position: i64,
}

/// 拖动排序时前端送来的一项
#[derive(Debug, Deserialize)]
pub struct OrderKey {
    pub id: i64,
    pub smart: bool,
}

fn check_kind(kind: &str) -> AppResult<()> {
    if kind == "manga" || kind == "video" {
        Ok(())
    } else {
        Err(msg("收藏夹只能是漫画或视频"))
    }
}

fn check_name(name: &str) -> AppResult<String> {
    let name = name.trim();
    if name.is_empty() {
        Err(msg("收藏夹要有名字"))
    } else {
        Ok(name.to_owned())
    }
}

/// 下一个位置（两种收藏夹一起算，新的排最后）
fn next_position(conn: &Connection, kind: &str) -> AppResult<i64> {
    Ok(conn.query_row(
        "SELECT max(COALESCE((SELECT max(position) FROM collection WHERE kind = ?1), -1),
                    COALESCE((SELECT max(position) FROM smart_collection WHERE kind = ?1), -1)) + 1",
        [kind],
        |r| r.get(0),
    )?)
}

/// 漫画或视频的全部收藏夹（普通 + 智能），按顺序
pub fn list(conn: &Connection, kind: &str) -> AppResult<Vec<CollectionInfo>> {
    check_kind(kind)?;
    let mut out: Vec<CollectionInfo> = Vec::new();
    {
        let mut stmt = conn.prepare(
            "SELECT c.id, c.name, c.position,
                    (SELECT COUNT(*) FROM collection_item ci JOIN item i ON i.id = ci.item_id
                      WHERE ci.collection_id = c.id AND i.hidden = 0 AND i.missing_since IS NULL)
             FROM collection c WHERE c.kind = ?1",
        )?;
        let rows: Vec<(i64, String, i64, i64)> =
            stmt.query_map([kind], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<Result<_, _>>()?;
        for (id, name, position, item_count) in rows {
            let mut covers = conn.prepare(
                "SELECT i.id FROM collection_item ci JOIN item i ON i.id = ci.item_id
                 WHERE ci.collection_id = ?1 AND i.hidden = 0 AND i.missing_since IS NULL ORDER BY ci.position DESC LIMIT 4",
            )?;
            let cover_ids = covers.query_map([id], |r| r.get(0))?.collect::<Result<_, _>>()?;
            out.push(CollectionInfo { id, smart: false, kind: kind.to_owned(), name, item_count, cover_ids, query: None, position });
        }
    }
    {
        let mut stmt = conn.prepare("SELECT id, name, position, query_json FROM smart_collection WHERE kind = ?1")?;
        let rows: Vec<(i64, String, i64, String)> =
            stmt.query_map([kind], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<Result<_, _>>()?;
        for (id, name, position, json) in rows {
            let mut query: FilterQuery = serde_json::from_str(&json).unwrap_or_default();
            query.kind = kind.to_owned();
            out.push(CollectionInfo {
                id,
                smart: true,
                kind: kind.to_owned(),
                name,
                item_count: filter::count(conn, &query)?,
                cover_ids: filter::first_ids(conn, &query, 4)?,
                query: Some(query),
                position,
            });
        }
    }
    out.sort_by_key(|c| (c.position, c.id));
    Ok(out)
}

pub fn create(conn: &Connection, kind: &str, name: &str) -> AppResult<i64> {
    check_kind(kind)?;
    let name = check_name(name)?;
    conn.execute(
        "INSERT INTO collection (kind, name, position, created_at) VALUES (?1, ?2, ?3, ?4)",
        params![kind, name, next_position(conn, kind)?, now_s()],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn create_smart(conn: &Connection, name: &str, query: &FilterQuery) -> AppResult<i64> {
    check_kind(&query.kind)?;
    let name = check_name(name)?;
    conn.execute(
        "INSERT INTO smart_collection (kind, name, query_json, position) VALUES (?1, ?2, ?3, ?4)",
        params![query.kind, name, serde_json::to_string(query).unwrap_or_default(), next_position(conn, &query.kind)?],
    )?;
    Ok(conn.last_insert_rowid())
}

/// 智能收藏夹换一组条件（在筛选页改了条件后「更新这个智能收藏夹」）
pub fn update_smart(conn: &Connection, id: i64, query: &FilterQuery) -> AppResult<()> {
    conn.execute(
        "UPDATE smart_collection SET query_json = ?1 WHERE id = ?2",
        params![serde_json::to_string(query).unwrap_or_default(), id],
    )?;
    Ok(())
}

pub fn rename(conn: &Connection, id: i64, smart: bool, name: &str) -> AppResult<()> {
    let name = check_name(name)?;
    let table = if smart { "smart_collection" } else { "collection" };
    conn.execute(&format!("UPDATE {table} SET name = ?1 WHERE id = ?2"), params![name, id])?;
    Ok(())
}

/// 删除收藏夹（作品本身不受影响）
pub fn delete(conn: &Connection, id: i64, smart: bool) -> AppResult<()> {
    let table = if smart { "smart_collection" } else { "collection" };
    conn.execute(&format!("DELETE FROM {table} WHERE id = ?1"), [id])?;
    Ok(())
}

/// 拖动排序：照送来的顺序重新编号（两种收藏夹一起）
pub fn reorder(conn: &Connection, order: &[OrderKey]) -> AppResult<()> {
    let tx = conn.unchecked_transaction()?;
    for (position, key) in order.iter().enumerate() {
        let table = if key.smart { "smart_collection" } else { "collection" };
        tx.execute(&format!("UPDATE {table} SET position = ?1 WHERE id = ?2"), params![position as i64, key.id])?;
    }
    tx.commit()?;
    Ok(())
}

/// 把作品加进收藏夹（已经在里面的跳过），回传真的加进去的 (收藏夹, 作品)，批量编辑的撤销要用
pub fn add_items(conn: &Connection, collection_ids: &[i64], item_ids: &[i64]) -> AppResult<Vec<(i64, i64)>> {
    let mut added = Vec::new();
    let now = now_s();
    for &cid in collection_ids {
        let kind: String =
            conn.query_row("SELECT kind FROM collection WHERE id = ?1", [cid], |r| r.get(0)).map_err(|_| msg("找不到这个收藏夹"))?;
        let mut position: i64 =
            conn.query_row("SELECT COALESCE(max(position), -1) FROM collection_item WHERE collection_id = ?1", [cid], |r| r.get(0))?;
        for &iid in item_ids {
            let item_kind: Option<String> = conn.query_row("SELECT kind FROM item WHERE id = ?1", [iid], |r| r.get(0)).optional()?;
            if item_kind.as_deref() != Some(kind.as_str()) {
                continue; // 漫画收藏夹只放漫画
            }
            position += 1;
            let n = conn.execute(
                "INSERT OR IGNORE INTO collection_item (collection_id, item_id, position, added_at) VALUES (?1, ?2, ?3, ?4)",
                params![cid, iid, position, now],
            )?;
            if n > 0 {
                added.push((cid, iid));
            }
        }
    }
    Ok(added)
}

pub fn remove_items(conn: &Connection, collection_id: i64, item_ids: &[i64]) -> AppResult<()> {
    for &iid in item_ids {
        conn.execute("DELETE FROM collection_item WHERE collection_id = ?1 AND item_id = ?2", [collection_id, iid])?;
    }
    Ok(())
}

/// 一部作品在哪些（普通）收藏夹里
pub fn of_item(conn: &Connection, item_id: i64) -> AppResult<Vec<i64>> {
    let mut stmt = conn.prepare("SELECT collection_id FROM collection_item WHERE item_id = ?1")?;
    let ids = stmt.query_map([item_id], |r| r.get(0))?.collect::<Result<_, _>>()?;
    Ok(ids)
}

/// 随机挑一部（「随机打开一部」）
pub fn random_item(conn: &Connection, id: i64, smart: bool) -> AppResult<Option<i64>> {
    if smart {
        let json: String = conn.query_row("SELECT query_json FROM smart_collection WHERE id = ?1", [id], |r| r.get(0))?;
        let query: FilterQuery = serde_json::from_str(&json).unwrap_or_default();
        let (sql, args) = filter::where_sql(conn, &query)?;
        return Ok(conn
            .query_row(
                &format!("SELECT i.id FROM item i LEFT JOIN item_video vi ON vi.item_id = i.id WHERE {sql} ORDER BY random() LIMIT 1"),
                rusqlite::params_from_iter(args),
                |r| r.get(0),
            )
            .optional()?);
    }
    Ok(conn
        .query_row(
            "SELECT i.id FROM collection_item ci JOIN item i ON i.id = ci.item_id
             WHERE ci.collection_id = ?1 AND i.hidden = 0 AND i.missing_since IS NULL ORDER BY random() LIMIT 1",
            [id],
            |r| r.get(0),
        )
        .optional()?)
}
