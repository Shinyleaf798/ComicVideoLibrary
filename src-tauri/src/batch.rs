//! 批量编辑与撤销（交接说明「批量编辑」，设计稿 BatchEdit）。
//!
//! 多选几部作品后一次做一件事：加标签、移除标签、加入收藏夹、设置语言、从库里移除（不删文件）。
//! 每次做完都把「改了什么」记下来（setting 的 `undo_batch`），Ctrl+Z 就照着反过来做一次。
//! 只记**最后一次**：撤销过就清掉，不能连续撤销好几次（交接说明也是「撤销上一次批量操作」）。

use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

use crate::collections;
use crate::error::{msg, AppResult};

/// 批量操作
#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum BatchOp {
    AddEntities { entity_ids: Vec<i64> },
    RemoveEntities { entity_ids: Vec<i64> },
    AddToCollections { collection_ids: Vec<i64> },
    /// 语言只能一个：先拿掉原来的语言，再加上这个
    SetLanguage { entity_id: i64 },
    /// 从库里移除（藏起来，不删文件）
    Hide,
}

/// 撤销要用的记录：这次真的改了哪些
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct UndoLog {
    label: String,
    /// 新加的 (作品, 标签)
    added_links: Vec<(i64, i64)>,
    /// 拿掉的 (作品, 标签)
    removed_links: Vec<(i64, i64)>,
    /// 新加进收藏夹的 (收藏夹, 作品)
    added_to_collections: Vec<(i64, i64)>,
    /// 这次藏起来的作品
    hidden: Vec<i64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchResult {
    /// 给使用者看的一句话：「给 12 本加上 2 个标签」
    pub label: String,
    /// 真的有变的有几处
    pub changed: usize,
}

const UNDO_KEY: &str = "undo_batch";

fn save_undo(conn: &Connection, log: &UndoLog) -> AppResult<()> {
    conn.execute(
        "INSERT INTO setting (key, value_json) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value_json = excluded.value_json",
        params![UNDO_KEY, serde_json::to_string(log).unwrap_or_default()],
    )?;
    Ok(())
}

fn link_exists(conn: &Connection, item: i64, entity: i64) -> AppResult<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM item_entity WHERE item_id = ?1 AND entity_id = ?2)",
        [item, entity],
        |r| r.get(0),
    )?)
}

/// 标签和作品是不是同一边（漫画的标签只给漫画）
fn same_scope(conn: &Connection, item: i64, entity: i64) -> AppResult<bool> {
    Ok(conn
        .query_row(
            "SELECT (SELECT kind FROM item WHERE id = ?1) = (SELECT scope FROM entity WHERE id = ?2)",
            [item, entity],
            |r| r.get::<_, Option<bool>>(0),
        )?
        .unwrap_or(false))
}

pub fn apply(conn: &Connection, item_ids: &[i64], op: BatchOp) -> AppResult<BatchResult> {
    if item_ids.is_empty() {
        return Err(msg("还没选作品"));
    }
    let n = item_ids.len();
    let tx = conn.unchecked_transaction()?;
    let mut log = UndoLog::default();
    match op {
        BatchOp::AddEntities { entity_ids } => {
            for &item in item_ids {
                for &entity in &entity_ids {
                    if same_scope(&tx, item, entity)? && !link_exists(&tx, item, entity)? {
                        tx.execute("INSERT INTO item_entity (item_id, entity_id) VALUES (?1, ?2)", [item, entity])?;
                        log.added_links.push((item, entity));
                    }
                }
            }
            log.label = format!("给 {n} 部加上 {} 个标签", entity_ids.len());
        }
        BatchOp::RemoveEntities { entity_ids } => {
            for &item in item_ids {
                for &entity in &entity_ids {
                    if link_exists(&tx, item, entity)? {
                        tx.execute("DELETE FROM item_entity WHERE item_id = ?1 AND entity_id = ?2", [item, entity])?;
                        log.removed_links.push((item, entity));
                    }
                }
            }
            log.label = format!("从 {n} 部移除 {} 个标签", entity_ids.len());
        }
        BatchOp::AddToCollections { collection_ids } => {
            log.added_to_collections = collections::add_items(&tx, &collection_ids, item_ids)?;
            log.label = format!("把 {n} 部加入 {} 个收藏夹", collection_ids.len());
        }
        BatchOp::SetLanguage { entity_id } => {
            let kind: String = tx.query_row("SELECT kind FROM entity WHERE id = ?1", [entity_id], |r| r.get(0))?;
            if kind != "language" {
                return Err(msg("这不是语言标签"));
            }
            for &item in item_ids {
                if !same_scope(&tx, item, entity_id)? {
                    continue;
                }
                // 拿掉原来的语言（不是这个的）
                let old: Vec<i64> = {
                    let mut stmt = tx.prepare(
                        "SELECT ie.entity_id FROM item_entity ie JOIN entity e ON e.id = ie.entity_id
                         WHERE ie.item_id = ?1 AND e.kind = 'language' AND e.id <> ?2",
                    )?;
                    let rows = stmt.query_map([item, entity_id], |r| r.get(0))?;
                    rows.collect::<Result<_, _>>()?
                };
                for e in old {
                    tx.execute("DELETE FROM item_entity WHERE item_id = ?1 AND entity_id = ?2", [item, e])?;
                    log.removed_links.push((item, e));
                }
                if !link_exists(&tx, item, entity_id)? {
                    tx.execute("INSERT INTO item_entity (item_id, entity_id) VALUES (?1, ?2)", [item, entity_id])?;
                    log.added_links.push((item, entity_id));
                }
            }
            log.label = format!("把 {n} 部的语言设成同一个");
        }
        BatchOp::Hide => {
            for &item in item_ids {
                if tx.execute("UPDATE item SET hidden = 1 WHERE id = ?1 AND hidden = 0", [item])? > 0 {
                    log.hidden.push(item);
                }
            }
            log.label = format!("从库里移除 {n} 部（文件没删）");
        }
    }
    let changed = log.added_links.len() + log.removed_links.len() + log.added_to_collections.len() + log.hidden.len();
    save_undo(&tx, &log)?;
    tx.commit()?;
    Ok(BatchResult { label: log.label, changed })
}

/// 撤销上一次批量操作。回传撤销的是什么（没有可以撤销的回传 None）
pub fn undo(conn: &Connection) -> AppResult<Option<String>> {
    let json: Option<String> = conn
        .query_row("SELECT value_json FROM setting WHERE key = ?1", [UNDO_KEY], |r| r.get(0))
        .ok();
    let Some(log) = json.and_then(|j| serde_json::from_str::<UndoLog>(&j).ok()).filter(|l| !l.label.is_empty()) else {
        return Ok(None);
    };
    let tx = conn.unchecked_transaction()?;
    for (item, entity) in &log.added_links {
        tx.execute("DELETE FROM item_entity WHERE item_id = ?1 AND entity_id = ?2", [item, entity])?;
    }
    for (item, entity) in &log.removed_links {
        tx.execute("INSERT OR IGNORE INTO item_entity (item_id, entity_id) VALUES (?1, ?2)", [item, entity])?;
    }
    for (collection, item) in &log.added_to_collections {
        tx.execute("DELETE FROM collection_item WHERE collection_id = ?1 AND item_id = ?2", [collection, item])?;
    }
    for item in &log.hidden {
        tx.execute("UPDATE item SET hidden = 0 WHERE id = ?1", [item])?;
    }
    tx.execute("DELETE FROM setting WHERE key = ?1", [UNDO_KEY])?;
    tx.commit()?;
    Ok(Some(log.label))
}

/// 现在有没有可以撤销的（回传那一次的说明）
pub fn pending(conn: &Connection) -> Option<String> {
    let json: String = conn.query_row("SELECT value_json FROM setting WHERE key = ?1", [UNDO_KEY], |r| r.get(0)).ok()?;
    serde_json::from_str::<UndoLog>(&json).ok().map(|l| l.label).filter(|l| !l.is_empty())
}
