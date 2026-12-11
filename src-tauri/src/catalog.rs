//! 名称与标签（M4）：作品标题四语言、作者 / 系列 / 角色 / 标签……（实体）和它们的名称、别名。
//!
//! 全是数据库操作，不依赖 Tauri（`tests/catalog.rs` 直接测）。`commands.rs` 只是把这些包成指令。
//!
//! - 每个名称存两份：`value`（显示用，原样）和 `value_norm`（搜索用的统一写法，见 names.rs）
//! - 日文名会自动生成罗马字（`is_auto = 1`）。使用者改过的罗马字 `is_auto = 0`，重新生成时不覆盖
//! - 名称怎么显示：按设置里的「显示语言顺序」，排第一的没有就往下退（[`name_order`]）
//! - **漫画和视频的标签分开**（`entity.scope`）：同名也是两个不同的标签，各自编辑、合并、算数量

use std::collections::HashMap;

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::error::{msg, AppResult};
use crate::names::{self, norm, romaji_of, LANGS};

/// 标签属于漫画还是视频
pub const SCOPES: &[&str] = &["manga", "video"];

/// 实体的种类
/// parody =「作品」：出自哪部动漫 / 游戏（FGO）；series =「系列」：同一部作品分好几集（富豪一族 1～6）
pub const ENTITY_KINDS: &[&str] = &["author", "group", "parody", "series", "character", "tag", "actor", "language", "category", "site"];

/// 默认的显示语言顺序：中文 → 日文 → 罗马字 → 英文（设置里可以改，例如改成 nhentai 那样罗马字优先）
pub const DEFAULT_ORDER: &[&str] = &["zh", "ja", "ja-Latn", "en"];

/// 作品大标题怎么显示（存在 setting 的 `names`：{"titleLang": "ja-Latn", "titleStyle": "short"}）
#[derive(Debug, Clone)]
pub struct TitlePrefs {
    /// 大标题先用哪个语言：ja-Latn（网站上的第一个，默认）/ ja / zh；没有就照显示顺序往下找
    pub lang: String,
    /// 简短：去掉 [社团 (作者)]、[中国翻訳]、[DL版] 这些括号和「|」后面汉化组加的那段
    pub short: bool,
}

pub fn title_prefs(conn: &Connection) -> TitlePrefs {
    let v: Option<serde_json::Value> = conn
        .query_row("SELECT value_json FROM setting WHERE key = 'names'", [], |r| r.get::<_, String>(0))
        .optional()
        .ok()
        .flatten()
        .and_then(|json| serde_json::from_str(&json).ok());
    let get = |key: &str| v.as_ref().and_then(|v| v.get(key)).and_then(|x| x.as_str()).map(str::to_owned);
    TitlePrefs {
        lang: get("titleLang").filter(|l| ["ja-Latn", "ja", "zh"].contains(&l.as_str())).unwrap_or_else(|| "ja-Latn".into()),
        short: get("titleStyle").as_deref() == Some("short"),
    }
}

/// 去掉标题前后的 [作者]、(活动)、[中国翻訳] 这些括号
pub fn clean_title(title: &str) -> String {
    let mut t = title.trim();
    loop {
        let before = t;
        for (open, close) in [('[', ']'), ('(', ')'), ('【', '】'), ('（', '）')] {
            if t.starts_with(open) {
                if let Some(end) = t.find(close) {
                    t = t[end + close.len_utf8()..].trim_start();
                }
            }
            if t.ends_with(close) {
                if let Some(start) = t.rfind(open) {
                    t = t[..start].trim_end();
                }
            }
        }
        if t == before {
            return t.to_owned();
        }
    }
}

/// 简短标题：只取「|」前面那段（后面是汉化组加的中文名），再去掉前后的括号
pub fn short_title(title: &str) -> String {
    let head = title.split('|').next().unwrap_or(title);
    let short = clean_title(head);
    if short.is_empty() { clean_title(title) } else { short }
}

/// 英文标题「|」后面汉化组加的中文名：`Choumei Elf … | 長壽精靈和弟子的自慰直播♥ (Sousou no Frieren) [Chinese]`
/// → `長壽精靈和弟子的自慰直播♥`。没有「|」或后面不是中日文字 → None
pub fn zh_from_english(title: &str) -> Option<String> {
    let (_, tail) = title.rsplit_once('|')?;
    let zh = clean_title(tail);
    let cjk = zh.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c));
    (cjk && !zh.is_empty()).then_some(zh)
}

/// 设置里的显示语言顺序（存在 setting 的 `names`：{"order": ["ja-Latn", "en", "zh", "ja"]}）
pub fn name_order(conn: &Connection) -> Vec<String> {
    let stored: Option<String> = conn
        .query_row("SELECT value_json FROM setting WHERE key = 'names'", [], |r| r.get(0))
        .optional()
        .ok()
        .flatten();
    let order: Vec<String> = stored
        .and_then(|json| serde_json::from_str::<serde_json::Value>(&json).ok())
        .and_then(|v| v.get("order").cloned())
        .and_then(|v| serde_json::from_value::<Vec<String>>(v).ok())
        .unwrap_or_default()
        .into_iter()
        .filter(|l| LANGS.contains(&l.as_str()))
        .collect();
    // 存坏了或缺了哪个语言：缺的照默认顺序补在后面
    let mut out = order;
    for lang in DEFAULT_ORDER {
        if !out.iter().any(|l| l == lang) {
            out.push((*lang).to_owned());
        }
    }
    out
}

/// 作品显示用的标题（SQL 片段），照现在的设置
pub fn item_title_sql(conn: &Connection) -> String {
    title_sql(&name_order(conn), &title_prefs(conn))
}

/// 作品显示用的标题（SQL 片段）：先用设置的「大标题语言」（自动生成的罗马字不算），没有就按显示顺序挑第一个有的，
/// 都没有就用文件名 `i.name`。简短模式经过 SQL 函数 `short_title`（db::open 注册的）
pub fn title_sql(order: &[String], prefs: &TitlePrefs) -> String {
    let lang = if LANGS.contains(&prefs.lang.as_str()) { prefs.lang.as_str() } else { "ja-Latn" };
    let first = format!("(SELECT t.value FROM item_title t WHERE t.item_id = i.id AND t.lang = '{lang}' AND t.is_auto = 0)");
    let parts: Vec<String> = std::iter::once(first).chain(order
        .iter()
        .filter(|l| LANGS.contains(&l.as_str()))
        .map(|l| format!("(SELECT t.value FROM item_title t WHERE t.item_id = i.id AND t.lang = '{l}')")))
        .collect();
    let titles = format!("COALESCE({})", parts.join(", "));
    if prefs.short {
        format!("COALESCE(short_title({titles}), i.name)")
    } else {
        format!("COALESCE({titles}, i.name)")
    }
}

// ---------------------------------------------------------------- 资料形状

/// 前端送来的一个名称
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NameInput {
    /// zh / ja / en / ja-Latn；别名可以没有语言
    pub lang: Option<String>,
    pub value: String,
    #[serde(default)]
    pub is_alias: bool,
    /// 这个罗马字是自动生成的、使用者没动过（存的时候会丢掉，按现在的日文名重新生成）
    #[serde(default)]
    pub is_auto: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntityName {
    pub id: i64,
    pub lang: Option<String>,
    pub value: String,
    pub is_auto: bool,
    pub is_alias: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entity {
    pub id: i64,
    /// manga / video
    pub scope: String,
    pub kind: String,
    pub names: Vec<EntityName>,
    /// 有几部作品用了它
    pub item_count: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Title {
    pub lang: String,
    pub value: String,
    #[serde(default)]
    pub is_auto: bool,
    /// 简短写法（只给前端显示用，存的时候不看）
    #[serde(default, skip_deserializing)]
    pub short: String,
}

// ---------------------------------------------------------------- 名称清理

/// 整理送来的名称：去空白、去空的、同语言只留第一个、别名去重；
/// 自动生成的罗马字丢掉（等一下按日文名重新生成），使用者自己填的罗马字留着
fn clean_names(names: Vec<NameInput>) -> Vec<NameInput> {
    let mut out: Vec<NameInput> = Vec::new();
    for mut n in names {
        n.value = n.value.trim().to_owned();
        if n.value.is_empty() || (n.is_auto && n.lang.as_deref() == Some("ja-Latn") && !n.is_alias) {
            continue;
        }
        if n.lang.as_deref().is_some_and(|l| !LANGS.contains(&l)) {
            n.lang = None;
        }
        let duplicate = out.iter().any(|o| {
            if n.is_alias || o.is_alias {
                norm(&o.value) == norm(&n.value)
            } else {
                o.lang == n.lang
            }
        });
        if !duplicate {
            out.push(n);
        }
    }
    out
}

fn insert_name(conn: &Connection, entity_id: i64, lang: Option<&str>, value: &str, is_auto: bool, is_alias: bool) -> AppResult<()> {
    conn.execute(
        "INSERT INTO entity_name (entity_id, lang, value, value_norm, is_auto, is_alias) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![entity_id, lang, value, norm(value), is_auto, is_alias],
    )?;
    Ok(())
}

/// 有日文名、没有（使用者填的）罗马字 → 补一个自动生成的
fn ensure_entity_romaji(conn: &Connection, entity_id: i64) -> AppResult<bool> {
    let ja: Option<String> = conn
        .query_row(
            "SELECT value FROM entity_name WHERE entity_id = ?1 AND lang = 'ja' AND is_alias = 0",
            [entity_id],
            |r| r.get(0),
        )
        .optional()?;
    let has_manual: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM entity_name WHERE entity_id = ?1 AND lang = 'ja-Latn' AND is_alias = 0 AND is_auto = 0)",
        [entity_id],
        |r| r.get(0),
    )?;
    if has_manual {
        return Ok(false);
    }
    conn.execute("DELETE FROM entity_name WHERE entity_id = ?1 AND lang = 'ja-Latn' AND is_alias = 0 AND is_auto = 1", [entity_id])?;
    match ja.as_deref().and_then(romaji_of) {
        Some(romaji) => {
            insert_name(conn, entity_id, Some("ja-Latn"), &romaji, true, false)?;
            Ok(true)
        }
        None => Ok(false),
    }
}

// ---------------------------------------------------------------- 交易

/// 在一个交易里做 `f`。**已经在交易里了**（例如 folder_tags 的大交易里调用 create_entity）
/// 就直接沿用外面那个 —— SQLite 不能在交易里再开交易
fn in_tx<T>(conn: &Connection, f: impl FnOnce(&Connection) -> AppResult<T>) -> AppResult<T> {
    if !conn.is_autocommit() {
        return f(conn);
    }
    let tx = conn.unchecked_transaction()?;
    let out = f(&tx)?;
    tx.commit()?;
    Ok(out)
}

// ---------------------------------------------------------------- 实体

pub fn check_kind(kind: &str) -> AppResult<()> {
    if ENTITY_KINDS.contains(&kind) {
        Ok(())
    } else {
        Err(msg(format!("不认识的种类：{kind}")))
    }
}

pub fn check_scope(scope: &str) -> AppResult<()> {
    if SCOPES.contains(&scope) {
        Ok(())
    } else {
        Err(msg(format!("只能是漫画或视频：{scope}")))
    }
}

/// 新建一个实体（作者、标签……），回传 id
pub fn create_entity(conn: &Connection, scope: &str, kind: &str, names: Vec<NameInput>) -> AppResult<i64> {
    check_scope(scope)?;
    check_kind(kind)?;
    let names = clean_names(names);
    if names.is_empty() {
        return Err(msg("至少要有一个名称"));
    }
    in_tx(conn, |tx| {
        tx.execute("INSERT INTO entity (scope, kind) VALUES (?1, ?2)", [scope, kind])?;
        let id = tx.last_insert_rowid();
        for n in &names {
            insert_name(tx, id, n.lang.as_deref(), &n.value, false, n.is_alias)?;
        }
        ensure_entity_romaji(tx, id)?;
        Ok(id)
    })
}

/// 整组换掉一个实体的名称（标签管理页的「编辑」）
pub fn save_entity_names(conn: &Connection, entity_id: i64, names: Vec<NameInput>) -> AppResult<()> {
    let names = clean_names(names);
    if names.is_empty() {
        return Err(msg("至少要有一个名称"));
    }
    in_tx(conn, |tx| {
        tx.execute("DELETE FROM entity_name WHERE entity_id = ?1", [entity_id])?;
        for n in &names {
            insert_name(tx, entity_id, n.lang.as_deref(), &n.value, false, n.is_alias)?;
        }
        ensure_entity_romaji(tx, entity_id)?;
        Ok(())
    })
}

/// 同一边（漫画 / 视频）、同一种类里，有没有哪个实体的某个名称（含别名）和 `value` 统一写法后一样
pub fn find_entity(conn: &Connection, scope: &str, kind: &str, value: &str) -> AppResult<Option<i64>> {
    Ok(conn
        .query_row(
            "SELECT e.id FROM entity e JOIN entity_name n ON n.entity_id = e.id
             WHERE e.scope = ?1 AND e.kind = ?2 AND n.value_norm = ?3 ORDER BY e.id LIMIT 1",
            params![scope, kind, norm(value)],
            |r| r.get(0),
        )
        .optional()?)
}

/// 找得到就用原来的，找不到就新建（名称语言由调用的人决定）
pub fn find_or_create(conn: &Connection, scope: &str, kind: &str, value: &str, lang: &str) -> AppResult<(i64, bool)> {
    if let Some(id) = find_entity(conn, scope, kind, value)? {
        return Ok((id, false));
    }
    let id = create_entity(conn, scope, kind, vec![NameInput { lang: Some(lang.to_owned()), value: value.to_owned(), is_alias: false, is_auto: false }])?;
    Ok((id, true))
}

/// 读一批实体（连名称和作品数）
fn load_entities(conn: &Connection, where_sql: &str, args: &[&dyn rusqlite::ToSql]) -> AppResult<Vec<Entity>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT e.id, e.kind,
                (SELECT COUNT(*) FROM item_entity ie JOIN item i ON i.id = ie.item_id WHERE ie.entity_id = e.id AND i.hidden = 0 AND i.missing_since IS NULL),
                e.scope
         FROM entity e {where_sql}"
    ))?;
    let mut entities: Vec<Entity> = stmt
        .query_map(args, |r| {
            Ok(Entity { id: r.get(0)?, kind: r.get(1)?, names: Vec::new(), item_count: r.get(2)?, scope: r.get(3)? })
        })?
        .collect::<Result<_, _>>()?;
    if entities.is_empty() {
        return Ok(entities);
    }
    // 名称一次查完，再分给各自的实体
    let ids: Vec<i64> = entities.iter().map(|e| e.id).collect();
    let mut stmt = conn.prepare(
        "SELECT entity_id, id, lang, value, is_auto, is_alias FROM entity_name
         WHERE entity_id IN (SELECT value FROM json_each(?1)) ORDER BY is_alias, id",
    )?;
    let mut by_entity: HashMap<i64, Vec<EntityName>> = HashMap::new();
    let rows = stmt.query_map([serde_json::to_string(&ids).unwrap_or_default()], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            EntityName { id: r.get(1)?, lang: r.get(2)?, value: r.get(3)?, is_auto: r.get(4)?, is_alias: r.get(5)? },
        ))
    })?;
    for row in rows {
        let (entity_id, name) = row?;
        by_entity.entry(entity_id).or_default().push(name);
    }
    for e in &mut entities {
        e.names = by_entity.remove(&e.id).unwrap_or_default();
    }
    Ok(entities)
}

pub fn get_entity(conn: &Connection, id: i64) -> AppResult<Entity> {
    load_entities(conn, "WHERE e.id = ?1", &[&id])?.pop().ok_or_else(|| msg("找不到这个标签"))
}

/// 漫画或视频那一边的某一种（或全部种类）实体，作品多的在前
pub fn list_entities(conn: &Connection, scope: &str, kind: Option<&str>) -> AppResult<Vec<Entity>> {
    let mut list = match kind {
        Some(k) => load_entities(conn, "WHERE e.scope = ?1 AND e.kind = ?2", &[&scope, &k])?,
        None => load_entities(conn, "WHERE e.scope = ?1", &[&scope])?,
    };
    list.sort_by(|a, b| b.item_count.cmp(&a.item_count).then(a.id.cmp(&b.id)));
    Ok(list)
}

/// 一部作品的全部实体
pub fn item_entities(conn: &Connection, item_id: i64) -> AppResult<Vec<Entity>> {
    load_entities(conn, "WHERE e.id IN (SELECT entity_id FROM item_entity WHERE item_id = ?1)", &[&item_id])
}

/// 编辑时的「输入提示」：名称（含别名）里包含每一段搜索词的实体
pub fn suggest_entities(conn: &Connection, scope: &str, kind: &str, query: &str, limit: usize) -> AppResult<Vec<Entity>> {
    let tokens = names::query_tokens(query);
    if tokens.is_empty() {
        return Ok(Vec::new());
    }
    let mut stmt = conn.prepare(
        "SELECT DISTINCT n.entity_id, n.value_norm FROM entity_name n JOIN entity e ON e.id = n.entity_id
         WHERE e.scope = ?1 AND e.kind = ?2",
    )?;
    let rows: Vec<(i64, String)> = stmt.query_map([scope, kind], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
    let mut ids: Vec<i64> = Vec::new();
    for (id, value) in rows {
        let hit = tokens.iter().any(|group| group.iter().all(|t| value.contains(t.as_str())));
        if hit && !ids.contains(&id) {
            ids.push(id);
        }
    }
    let mut found = load_entities(conn, "WHERE e.id IN (SELECT value FROM json_each(?1))", &[&serde_json::to_string(&ids).unwrap_or_default()])?;
    found.sort_by_key(|e| std::cmp::Reverse(e.item_count));
    found.truncate(limit);
    Ok(found)
}

pub fn link(conn: &Connection, item_id: i64, entity_id: i64, linked: bool) -> AppResult<()> {
    if linked {
        // 漫画的标签只能给漫画、视频的只能给视频
        let same: bool = conn
            .query_row(
                "SELECT (SELECT kind FROM item WHERE id = ?1) = (SELECT scope FROM entity WHERE id = ?2)",
                [item_id, entity_id],
                |r| r.get(0),
            )
            .unwrap_or(false);
        if !same {
            return Err(msg("漫画的标签只能用在漫画上，视频的只能用在视频上"));
        }
        conn.execute("INSERT OR IGNORE INTO item_entity (item_id, entity_id) VALUES (?1, ?2)", [item_id, entity_id])?;
    } else {
        conn.execute("DELETE FROM item_entity WHERE item_id = ?1 AND entity_id = ?2", [item_id, entity_id])?;
    }
    Ok(())
}

/// 合并重复的实体：`sources` 的作品和名称都搬到 `target`，然后删掉 `sources`。
/// 搬过去的名称：target 还没有那个语言就保留语言，有了就变成别名（不会丢）
pub fn merge_entities(conn: &Connection, target: i64, sources: &[i64]) -> AppResult<()> {
    in_tx(conn, |tx| {
        let target_kind: String = tx
            .query_row("SELECT scope || '/' || kind FROM entity WHERE id = ?1", [target], |r| r.get(0))
            .map_err(|_| msg("找不到要合并进去的那一个"))?;
        for &source in sources.iter().filter(|&&s| s != target) {
            let kind: String = tx
                .query_row("SELECT scope || '/' || kind FROM entity WHERE id = ?1", [source], |r| r.get(0))
                .map_err(|_| msg("找不到要合并的标签"))?;
            if kind != target_kind {
                return Err(msg("只能合并同一边、同一种类的（例如漫画的作者和漫画的作者）"));
            }
            tx.execute("INSERT OR IGNORE INTO item_entity (item_id, entity_id) SELECT item_id, ?1 FROM item_entity WHERE entity_id = ?2", [target, source])?;
            let names: Vec<(Option<String>, String, bool)> = {
                let mut stmt = tx.prepare("SELECT lang, value, is_alias FROM entity_name WHERE entity_id = ?1 AND is_auto = 0")?;
                let rows = stmt.query_map([source], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
                rows.collect::<Result<_, _>>()?
            };
            for (lang, value, is_alias) in names {
                let exists: bool = tx.query_row(
                    "SELECT EXISTS (SELECT 1 FROM entity_name WHERE entity_id = ?1 AND value_norm = ?2)",
                    params![target, norm(&value)],
                    |r| r.get(0),
                )?;
                if exists {
                    continue;
                }
                let lang_taken: bool = match &lang {
                    Some(l) if !is_alias => tx.query_row(
                        "SELECT EXISTS (SELECT 1 FROM entity_name WHERE entity_id = ?1 AND lang = ?2 AND is_alias = 0 AND is_auto = 0)",
                        params![target, l],
                        |r| r.get(0),
                    )?,
                    _ => true,
                };
                insert_name(tx, target, lang.as_deref(), &value, false, is_alias || lang_taken)?;
            }
            tx.execute("UPDATE source SET site_entity_id = ?1 WHERE site_entity_id = ?2", [target, source])?;
            tx.execute("DELETE FROM entity WHERE id = ?1", [source])?;
        }
        ensure_entity_romaji(tx, target)?;
        Ok(())
    })
}

pub fn delete_entity(conn: &Connection, id: i64) -> AppResult<()> {
    conn.execute("UPDATE source SET site_entity_id = NULL WHERE site_entity_id = ?1", [id])?;
    conn.execute("DELETE FROM entity WHERE id = ?1", [id])?;
    Ok(())
}

// ---------------------------------------------------------------- 作品标题

pub fn item_titles(conn: &Connection, item_id: i64) -> AppResult<Vec<Title>> {
    let mut stmt = conn.prepare("SELECT lang, value, is_auto FROM item_title WHERE item_id = ?1")?;
    let rows = stmt.query_map([item_id], |r| {
        let value: String = r.get(1)?;
        Ok(Title { lang: r.get(0)?, short: short_title(&value), value, is_auto: r.get(2)? })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn ensure_title_romaji(conn: &Connection, item_id: i64) -> AppResult<bool> {
    let ja: Option<String> =
        conn.query_row("SELECT value FROM item_title WHERE item_id = ?1 AND lang = 'ja'", [item_id], |r| r.get(0)).optional()?;
    let manual: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM item_title WHERE item_id = ?1 AND lang = 'ja-Latn' AND is_auto = 0)",
        [item_id],
        |r| r.get(0),
    )?;
    if manual {
        return Ok(false);
    }
    conn.execute("DELETE FROM item_title WHERE item_id = ?1 AND lang = 'ja-Latn'", [item_id])?;
    match ja.as_deref().and_then(romaji_of) {
        Some(romaji) => {
            conn.execute(
                "INSERT INTO item_title (item_id, lang, value, value_norm, is_auto) VALUES (?1, 'ja-Latn', ?2, ?3, 1)",
                params![item_id, romaji, norm(&romaji)],
            )?;
            Ok(true)
        }
        None => Ok(false),
    }
}

/// 整组换掉一部作品的标题。罗马字没填（或是自动的）就按日文标题重新生成
pub fn save_item_titles(conn: &Connection, item_id: i64, titles: Vec<Title>) -> AppResult<()> {
    in_tx(conn, |tx| {
        tx.execute("DELETE FROM item_title WHERE item_id = ?1", [item_id])?;
        for t in titles {
            let value = t.value.trim();
            if value.is_empty() || !LANGS.contains(&t.lang.as_str()) || (t.lang == "ja-Latn" && t.is_auto) {
                continue;
            }
            tx.execute(
                "INSERT OR REPLACE INTO item_title (item_id, lang, value, value_norm, is_auto) VALUES (?1, ?2, ?3, ?4, 0)",
                params![item_id, t.lang, value, norm(value)],
            )?;
        }
        ensure_title_romaji(tx, item_id)?;
        Ok(())
    })
}

/// 补全罗马字：有日文名、罗马字是空的或自动生成的，全部重新生成一次。回传生成了几个
pub fn regen_romaji(conn: &Connection) -> AppResult<usize> {
    in_tx(conn, |tx| {
        let mut count = 0;
        let items: Vec<i64> = {
            let mut stmt = tx.prepare("SELECT DISTINCT item_id FROM item_title WHERE lang = 'ja'")?;
            let rows = stmt.query_map([], |r| r.get(0))?;
            rows.collect::<Result<_, _>>()?
        };
        for id in items {
            count += usize::from(ensure_title_romaji(tx, id)?);
        }
        let entities: Vec<i64> = {
            let mut stmt = tx.prepare("SELECT DISTINCT entity_id FROM entity_name WHERE lang = 'ja' AND is_alias = 0")?;
            let rows = stmt.query_map([], |r| r.get(0))?;
            rows.collect::<Result<_, _>>()?
        };
        for id in entities {
            count += usize::from(ensure_entity_romaji(tx, id)?);
        }
        Ok(count)
    })
}

/// 文件名的统一写法（item.name_norm）：搜索时文件名也算一个名称。
/// 新扫描的作品写入时就会算；这里补旧的（升级到第 4 版资料库之后第一次开软件时）
pub fn backfill_name_norm(conn: &Connection) -> AppResult<usize> {
    let rows: Vec<(i64, String)> = {
        let mut stmt = conn.prepare("SELECT id, name FROM item WHERE name_norm IS NULL")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect::<Result<_, _>>()?
    };
    in_tx(conn, |tx| {
        for (id, name) in &rows {
            tx.execute("UPDATE item SET name_norm = ?1 WHERE id = ?2", params![norm(name), id])?;
        }
        Ok(rows.len())
    })
}

/// 同时连着漫画和视频的标签（第 5 版资料库以前共用的）拆成两个：复制一个视频的，把视频作品改连过去。
/// 开软件时跑一次，平常什么都不会做。回传拆了几个
pub fn split_mixed_scopes(conn: &Connection) -> AppResult<usize> {
    let mixed: Vec<i64> = {
        let mut stmt = conn.prepare(
            "SELECT e.id FROM entity e WHERE e.scope = 'manga'
               AND EXISTS (SELECT 1 FROM item_entity ie JOIN item i ON i.id = ie.item_id WHERE ie.entity_id = e.id AND i.kind = 'video')",
        )?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        rows.collect::<Result<_, _>>()?
    };
    if mixed.is_empty() {
        return Ok(0);
    }
    in_tx(conn, |tx| {
        for &id in &mixed {
            tx.execute("INSERT INTO entity (scope, kind) SELECT 'video', kind FROM entity WHERE id = ?1", [id])?;
            let copy = tx.last_insert_rowid();
            tx.execute(
                "INSERT INTO entity_name (entity_id, lang, value, value_norm, is_auto, is_alias)
                 SELECT ?1, lang, value, value_norm, is_auto, is_alias FROM entity_name WHERE entity_id = ?2",
                [copy, id],
            )?;
            tx.execute(
                "UPDATE item_entity SET entity_id = ?1
                 WHERE entity_id = ?2 AND item_id IN (SELECT id FROM item WHERE kind = 'video')",
                [copy, id],
            )?;
        }
        Ok(mixed.len())
    })
}

/// 合并建议（标签页的「可能是同一个」）：同一边、同种类（作者 / 作品 / 系列）的两个标签，
/// - 一个只有中文 / 日文名、另一个只有英文 / 罗马字名（像是从文件夹来的和从网站抓来的）
/// - 而且小的那个的作品全都在大的那个里面
///
/// 回传 (留下的, 要并进去的, 共同的作品数)。只是建议，要使用者按了才合并
pub fn merge_suggestions(conn: &Connection, scope: &str) -> AppResult<Vec<(Entity, Entity, usize)>> {
    let mut out = Vec::new();
    for kind in ["author", "group", "parody", "series"] {
        let list = list_entities(conn, scope, Some(kind))?;
        let items = |id: i64| -> AppResult<Vec<i64>> {
            let mut stmt = conn.prepare("SELECT item_id FROM item_entity WHERE entity_id = ?1")?;
            let rows = stmt.query_map([id], |r| r.get(0))?;
            Ok(rows.collect::<Result<_, _>>()?)
        };
        let script = |e: &Entity| -> (bool, bool) {
            let cjk = e.names.iter().any(|n| matches!(n.lang.as_deref(), Some("zh" | "ja")));
            let latin = e.names.iter().any(|n| matches!(n.lang.as_deref(), Some("en" | "ja-Latn")) && !n.is_auto);
            (cjk, latin)
        };
        for (i, a) in list.iter().enumerate() {
            for b in list.iter().skip(i + 1) {
                let (a_cjk, a_latin) = script(a);
                let (b_cjk, b_latin) = script(b);
                // 一边只有中日文、一边只有英文 / 罗马字
                if !((a_cjk && !a_latin && b_latin && !b_cjk) || (b_cjk && !b_latin && a_latin && !a_cjk)) {
                    continue;
                }
                let (big, small) = if a.item_count >= b.item_count { (a, b) } else { (b, a) };
                let small_items = items(small.id)?;
                if small_items.is_empty() {
                    continue;
                }
                let big_items = items(big.id)?;
                if small_items.iter().all(|x| big_items.contains(x)) {
                    // 留中文的那个（使用者自己的名字），英文的并进去
                    let (keep, merge) = if script(big).0 { (big, small) } else { (small, big) };
                    out.push((keep.clone(), merge.clone(), small_items.len()));
                }
            }
        }
    }
    Ok(out)
}
