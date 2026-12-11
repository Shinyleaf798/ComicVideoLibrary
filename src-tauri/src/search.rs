//! 搜索（交接说明「搜索结果页」）：
//!
//! - 上面：名称对得上的作者 / 系列 / 角色 / 标签……（每个带几部作品的封面）
//! - 下面：作品，每部标出**为什么**会出现（「匹配：日文名」「通过作者「某人」」「匹配：nhentai 编号」）
//!
//! 怎么算「对得上」：搜索词按空格拆开、变成统一写法（names::query_tokens），
//! **每一段都要出现在同一个名称里**（所以 `miku hatsune` 也找得到 `Hatsune Miku`）。
//! 搜索词有假名时，另外用转成罗马字的版本再找一次。
//!
//! 资料量是几千部作品、几千个名称，直接全部读出来在 Rust 里比，比拼 SQL 简单，也够快（几毫秒）。

use std::collections::{HashMap, HashSet};

use rusqlite::Connection;
use serde::Serialize;

use crate::catalog::{self, Entity};
use crate::error::AppResult;
use crate::names;

/// 实体的中文名称（命中原因要用）
pub fn kind_label(kind: &str) -> &'static str {
    match kind {
        "author" => "作者",
        "group" => "社团",
        "parody" => "作品",
        "series" => "系列",
        "character" => "角色",
        "tag" => "标签",
        "actor" => "演员",
        "language" => "语言",
        "category" => "分类",
        "site" => "来源",
        _ => "标签",
    }
}

fn lang_label(lang: Option<&str>, is_alias: bool) -> &'static str {
    if is_alias {
        return "别名";
    }
    match lang {
        Some("zh") => "中文名",
        Some("ja") => "日文名",
        Some("en") => "英文名",
        Some("ja-Latn") => "罗马字",
        _ => "名称",
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntityHit {
    #[serde(flatten)]
    pub entity: Entity,
    /// 命中的是哪个名称（「匹配：别名」之类）
    pub reason: String,
    /// 几部作品的 id（显示小封面用，最多 4 个）
    pub cover_ids: Vec<i64>,
}

#[derive(Debug)]
pub struct ItemHit {
    pub id: i64,
    pub reason: String,
}

pub struct SearchResult {
    pub entities: Vec<EntityHit>,
    pub items: Vec<ItemHit>,
}

/// 统一写法后的名称，有没有对上任何一组搜索词
fn hit(groups: &[Vec<String>], value_norm: &str) -> bool {
    groups.iter().any(|tokens| tokens.iter().all(|t| value_norm.contains(t.as_str())))
}

/// 搜索词是不是一个编号（`123456` 或 `#123456`）
fn number_of(query: &str) -> Option<&str> {
    let q = query.trim().trim_start_matches('#');
    (q.len() >= 3 && q.len() <= 10 && q.bytes().all(|b| b.is_ascii_digit())).then_some(q)
}

/// 搜 `kind`（manga / video）的作品，最多 `limit` 部
pub fn search(conn: &Connection, query: &str, kind: &str, limit: usize) -> AppResult<SearchResult> {
    let groups = names::query_tokens(query);
    let order = catalog::name_order(conn);
    let mut items: Vec<ItemHit> = Vec::new();
    let mut seen: HashSet<i64> = HashSet::new();
    let mut push = |items: &mut Vec<ItemHit>, id: i64, reason: String| {
        if seen.insert(id) {
            items.push(ItemHit { id, reason });
        }
    };

    // ---- 1. 编号：来源编号对得上，或文件名开头就是这个编号 ----
    if let Some(number) = number_of(query) {
        let mut stmt = conn.prepare(
            "SELECT s.item_id, COALESCE((SELECT value FROM entity_name WHERE entity_id = s.site_entity_id ORDER BY is_alias LIMIT 1), '来源')
             FROM source s JOIN item i ON i.id = s.item_id WHERE i.kind = ?1 AND i.hidden = 0 AND i.missing_since IS NULL AND s.external_id = ?2",
        )?;
        let rows: Vec<(i64, String)> = stmt.query_map([kind, number], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
        for (id, site) in rows {
            push(&mut items, id, format!("匹配：{site} 编号 #{number}"));
        }
    }
    if groups.is_empty() {
        return Ok(SearchResult { entities: Vec::new(), items });
    }

    // ---- 2. 作品本身的名称：标题（四语言）、文件名 ----
    {
        let mut stmt = conn.prepare(
            "SELECT t.item_id, t.lang, t.value_norm FROM item_title t JOIN item i ON i.id = t.item_id WHERE i.kind = ?1 AND i.hidden = 0 AND i.missing_since IS NULL",
        )?;
        let rows: Vec<(i64, String, String)> =
            stmt.query_map([kind], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?;
        for (id, lang, value) in rows {
            if hit(&groups, &value) {
                push(&mut items, id, format!("匹配：{}", lang_label(Some(&lang), false)));
            }
        }
        let mut stmt = conn.prepare("SELECT id, name_norm FROM item WHERE kind = ?1 AND hidden = 0 AND missing_since IS NULL AND name_norm IS NOT NULL ORDER BY added_at DESC")?;
        let rows: Vec<(i64, String)> = stmt.query_map([kind], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
        for (id, value) in rows {
            if hit(&groups, &value) {
                push(&mut items, id, "匹配：文件名".to_owned());
            }
        }
    }

    // ---- 3. 作者 / 标签……：名称对得上的实体，和用了它们的作品 ----
    let mut entity_reason: HashMap<i64, String> = HashMap::new();
    {
        let mut stmt = conn.prepare("SELECT entity_id, lang, is_alias, value_norm FROM entity_name ORDER BY is_alias, id")?;
        let rows: Vec<(i64, Option<String>, bool, String)> =
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<Result<_, _>>()?;
        for (id, lang, is_alias, value) in rows {
            if hit(&groups, &value) {
                entity_reason.entry(id).or_insert_with(|| format!("匹配：{}", lang_label(lang.as_deref(), is_alias)));
            }
        }
    }
    let ids: Vec<i64> = entity_reason.keys().copied().collect();
    let mut entities: Vec<EntityHit> = Vec::new();
    for entity in catalog::list_entities(conn, kind, None)?.into_iter().filter(|e| ids.contains(&e.id)) {
        // 只列出「这一边」（漫画或视频）有作品的
        let mut stmt = conn.prepare(
            "SELECT i.id FROM item_entity ie JOIN item i ON i.id = ie.item_id
             WHERE ie.entity_id = ?1 AND i.kind = ?2 AND i.hidden = 0 AND i.missing_since IS NULL ORDER BY i.has_thumb DESC, i.added_at DESC",
        )?;
        let item_ids: Vec<i64> = stmt.query_map((entity.id, kind), |r| r.get(0))?.collect::<Result<_, _>>()?;
        if item_ids.is_empty() {
            continue;
        }
        let display = display_name(&entity, &order);
        for &id in &item_ids {
            push(&mut items, id, format!("通过{}「{display}」", kind_label(&entity.kind)));
        }
        entities.push(EntityHit {
            reason: entity_reason.remove(&entity.id).unwrap_or_default(),
            cover_ids: item_ids.into_iter().take(4).collect(),
            entity,
        });
    }

    items.truncate(limit);
    Ok(SearchResult { entities, items })
}

/// 实体的显示名称：按显示顺序挑第一个有的语言，都没有就用第一个名称
pub fn display_name(entity: &Entity, order: &[String]) -> String {
    order
        .iter()
        .find_map(|lang| entity.names.iter().find(|n| !n.is_alias && n.lang.as_deref() == Some(lang.as_str())))
        .or_else(|| entity.names.first())
        .map(|n| n.value.clone())
        .unwrap_or_default()
}
