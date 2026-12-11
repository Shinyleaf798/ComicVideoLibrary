//! 多条件筛选（交接说明「多条件筛选」，设计稿 Filter / VideoFilter）。
//!
//! 条件是一组标签（作者、语言、角色……）：
//! - **全部满足**（`all`）：每一个条件都要有
//! - **同类任一满足**（`kindAny`）：同一种类里有一个就行，不同种类之间仍然都要有
//!   （例：作者 A 或作者 B，而且语言是中文）
//! - **排除**：有其中任何一个就不要
//! - 视频另外有：时长范围、画质（短边至少几 p）、只看有时间标记的
//!
//! 智能收藏夹存的就是这个 [`FilterQuery`]（JSON），打开时重新筛一次，作品会自动跟着变。

use std::collections::BTreeMap;

use rusqlite::types::Value;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::error::{msg, AppResult};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FilterQuery {
    /// manga / video
    pub kind: String,
    /// 要有的标签
    pub include: Vec<i64>,
    /// 不要的标签
    pub exclude: Vec<i64>,
    /// all（全部满足）/ kindAny（同类任一满足）
    pub mode: String,
    // ---- 视频才有 ----
    pub min_duration_s: Option<f64>,
    pub max_duration_s: Option<f64>,
    /// 画质：短边至少几像素（720 / 1080 / 2000…）
    pub min_height: Option<i64>,
    /// 只看有时间标记的
    pub has_markers: bool,
    /// 只看还没抓到资料的（没有编号、还没抓、上次失败）—— 首页暂时的「还没抓到资料的」按钮用
    pub unfetched: bool,
}

/// 筛选条件 → SQL 的 WHERE 片段（接在 `item_select` 后面，作品的别名是 `i`、视频是 `vi`）和参数
pub fn where_sql(conn: &Connection, q: &FilterQuery) -> AppResult<(String, Vec<Value>)> {
    if q.kind != "manga" && q.kind != "video" {
        return Err(msg("只能筛漫画或视频"));
    }
    let mut parts = vec!["i.hidden = 0 AND i.missing_since IS NULL".to_owned(), "i.kind = ?".to_owned()];
    let mut args: Vec<Value> = vec![Value::Text(q.kind.clone())];
    let has = "EXISTS (SELECT 1 FROM item_entity x WHERE x.item_id = i.id AND x.entity_id";

    if q.mode == "kindAny" {
        // 先把条件按种类分组：同一组里有一个就行
        let mut groups: BTreeMap<String, Vec<i64>> = BTreeMap::new();
        for &id in &q.include {
            let kind: Option<String> = conn.query_row("SELECT kind FROM entity WHERE id = ?1", [id], |r| r.get(0)).ok();
            if let Some(kind) = kind {
                groups.entry(kind).or_default().push(id);
            }
        }
        for ids in groups.values() {
            parts.push(format!("{has} IN (SELECT value FROM json_each(?)))"));
            args.push(Value::Text(serde_json::to_string(ids).unwrap_or_default()));
        }
    } else {
        for &id in &q.include {
            parts.push(format!("{has} = ?)"));
            args.push(Value::Integer(id));
        }
    }
    if !q.exclude.is_empty() {
        parts.push(format!("NOT {has} IN (SELECT value FROM json_each(?)))"));
        args.push(Value::Text(serde_json::to_string(&q.exclude).unwrap_or_default()));
    }
    if q.unfetched {
        parts.push(
            "NOT EXISTS (SELECT 1 FROM source s WHERE s.item_id = i.id AND s.fetched_at IS NOT NULL AND s.fetch_error IS NULL)"
                .to_owned(),
        );
    }
    if q.kind == "video" {
        if let Some(min) = q.min_duration_s {
            parts.push("vi.duration_s >= ?".to_owned());
            args.push(Value::Real(min));
        }
        if let Some(max) = q.max_duration_s {
            parts.push("vi.duration_s <= ?".to_owned());
            args.push(Value::Real(max));
        }
        if let Some(h) = q.min_height {
            // 按短边算（直的视频也对），和前端的 720p / 1080p 标签同一个规则
            parts.push("min(vi.width, vi.height) >= ?".to_owned());
            args.push(Value::Integer(h));
        }
        if q.has_markers {
            parts.push("EXISTS (SELECT 1 FROM marker mk WHERE mk.item_id = i.id)".to_owned());
        }
    }
    Ok((parts.join(" AND "), args))
}

/// 符合条件的有几部
pub fn count(conn: &Connection, q: &FilterQuery) -> AppResult<i64> {
    let (sql, args) = where_sql(conn, q)?;
    Ok(conn.query_row(
        &format!("SELECT COUNT(*) FROM item i LEFT JOIN item_video vi ON vi.item_id = i.id WHERE {sql}"),
        rusqlite::params_from_iter(args),
        |r| r.get(0),
    )?)
}

/// 符合条件的前几部的 id（收藏夹卡片的小封面用）
pub fn first_ids(conn: &Connection, q: &FilterQuery, limit: usize) -> AppResult<Vec<i64>> {
    let (sql, mut args) = where_sql(conn, q)?;
    args.push(Value::Integer(limit as i64));
    let mut stmt = conn.prepare(&format!(
        "SELECT i.id FROM item i LEFT JOIN item_video vi ON vi.item_id = i.id WHERE {sql}
         ORDER BY i.has_thumb DESC, i.added_at DESC LIMIT ?"
    ))?;
    let ids = stmt.query_map(rusqlite::params_from_iter(args), |r| r.get(0))?.collect::<Result<_, _>>()?;
    Ok(ids)
}
