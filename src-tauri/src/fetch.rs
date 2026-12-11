//! 按编号抓取资料（交接说明「按编号抓取资料」，设计稿 FetchMeta）。现在支持 nhentai。
//!
//! 流程：抓（[`fetch_nhentai`]）→ 和现在的资料比对，做成「建议」（[`propose`]）→ 使用者勾选 → 套用（[`apply`]）。
//!
//! nhentai 的资料怎么对应（用户决定，2026-12-10）：
//!
//! | nhentai | 这里 | 说明 |
//! | --- | --- | --- |
//! | artist、group（社团） | 作者 | 社团并入作者 |
//! | parody | 作品 | `original` 记成「原创」 |
//! | character | 角色 | |
//! | tag | 标签 | 套用中文对照表（tag_zh.json）；在跳过清单里的不要 |
//! | language、category | — | 不要（用户只收中文作品） |
//!
//! 规矩：
//! - 每个网站两次请求之间至少隔几秒（设置的 `fetch.interval`，最少 3 秒）
//! - 只抓库里已经有的作品（按它的来源编号）
//! - 冲突的项目（现在已经有、而且和抓到的不一样）默认不勾，不会直接覆盖

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::catalog::{self, Entity, NameInput, Title};
use crate::error::{msg, AppResult};
use crate::names::norm;

/// 抓网页用的浏览器标识（nhentai 会挡掉不像浏览器的请求）
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36";

/// 预设的跳过清单：和作品内容无关的 tag（设置页可以改）
pub const DEFAULT_SKIP_TAGS: &[&str] = &[
    "sole female",
    "sole male",
    "mosaic censorship",
    "uncensored",
    "rough translation",
    "extraneous ads",
    "multi-work series",
    "story arc",
    "tankoubon",
    "group",
];

// ---------------------------------------------------------------- 设置

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FetchPrefs {
    /// 两次请求之间至少隔几秒（不会少于 3）
    pub interval: f64,
    /// 抓到也不要的 tag（nhentai 的英文原名）
    pub skip_tags: Vec<String>,
}

impl Default for FetchPrefs {
    fn default() -> Self {
        Self { interval: 3.0, skip_tags: DEFAULT_SKIP_TAGS.iter().map(|s| (*s).to_owned()).collect() }
    }
}

/// 设置的 `fetch`（存坏了或没存过就用预设）
pub fn prefs(conn: &Connection) -> FetchPrefs {
    let mut p: FetchPrefs = conn
        .query_row("SELECT value_json FROM setting WHERE key = 'fetch'", [], |r| r.get::<_, String>(0))
        .optional()
        .ok()
        .flatten()
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default();
    p.interval = p.interval.max(3.0);
    p
}

// ---------------------------------------------------------------- 中文对照表

/// tag 的中文对照（英文原名 → 中文），内嵌在程序里
pub fn tag_zh(name: &str) -> Option<&'static str> {
    static TABLE: OnceLock<HashMap<String, String>> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let mut map: HashMap<String, String> = serde_json::from_str(include_str!("tag_zh.json")).unwrap_or_default();
        map.remove("_说明");
        map
    });
    table.get(name).map(String::as_str)
}

// ---------------------------------------------------------------- 抓取

/// 上一次请求的时间（所有线程共用：批量抓取和单独抓取不会挤在一起）
fn last_request() -> &'static Mutex<Option<Instant>> {
    static LAST: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();
    LAST.get_or_init(|| Mutex::new(None))
}

/// 等到离上一次请求够久了才放行
fn wait_turn(interval: f64) {
    let mut last = last_request().lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(at) = *last {
        let wait = Duration::from_secs_f64(interval).saturating_sub(at.elapsed());
        if !wait.is_zero() {
            std::thread::sleep(wait);
        }
    }
    *last = Some(Instant::now());
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Gallery {
    pub id: String,
    pub title_english: String,
    pub title_japanese: String,
    pub title_pretty: String,
    pub pages: Option<i64>,
    /// (nhentai 的种类, 英文原名)
    pub tags: Vec<(String, String)>,
}

fn http_get(url: &str) -> AppResult<String> {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    // TLS：Windows 自带的 SChannel，证书也交给系统验证（防毒软件、公司网络装的证书也认得）
    let tls = TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .tls_config(tls)
        .build()
        .into();
    let mut response = agent.get(url).header("User-Agent", USER_AGENT).call().map_err(|e| match e {
        ureq::Error::StatusCode(404) => msg("nhentai 上找不到这个编号（可能被删掉了）"),
        ureq::Error::StatusCode(code) => msg(format!("nhentai 回了错误 {code}（可能是请求太快或被挡，过一会儿再试）")),
        other => msg(format!("连不上 nhentai：{other}")),
    })?;
    response.body_mut().read_to_string().map_err(|e| msg(format!("读不了 nhentai 的回应：{e}")))
}

/// 抓一本（会等到离上一次请求够久）
pub fn fetch_nhentai(id: &str, interval: f64) -> AppResult<Gallery> {
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
        return Err(msg("nhentai 编号要是数字"));
    }
    wait_turn(interval);
    let body = http_get(&format!("https://nhentai.net/api/v2/galleries/{id}"))?;
    parse_gallery(&body)
}

/// nhentai v2 API 的回应 → Gallery（拆出来方便测试）
pub fn parse_gallery(body: &str) -> AppResult<Gallery> {
    let v: serde_json::Value = serde_json::from_str(body).map_err(|e| msg(format!("nhentai 的回应看不懂：{e}")))?;
    let text = |p: &str| v["title"][p].as_str().unwrap_or_default().to_owned();
    let tags = v["tags"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|t| Some((t["type"].as_str()?.to_owned(), t["name"].as_str()?.to_owned())))
                .collect()
        })
        .unwrap_or_default();
    Ok(Gallery {
        id: v["id"].as_i64().map(|n| n.to_string()).unwrap_or_default(),
        title_english: text("english"),
        title_japanese: text("japanese"),
        title_pretty: text("pretty"),
        pages: v["num_pages"].as_i64(),
        tags,
    })
}

pub use crate::catalog::clean_title;

// ---------------------------------------------------------------- 建议

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposedTitle {
    pub lang: String,
    pub current: Option<String>,
    pub fetched: String,
    /// 默认勾不勾：现在是空的才勾（有不一样的就是冲突，不勾）
    pub checked: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposedEntity {
    /// 对应到这里的种类（author / parody / character / tag）
    pub kind: String,
    /// nhentai 的原名（英文 / 罗马字）
    pub name: String,
    /// nhentai 的种类（artist / group / parody / character / tag）
    pub nh_type: String,
    /// 中文名：对照表的，或「原创」
    pub zh: Option<String>,
    /// 库里已经有的同一个标签（按名称、别名、中文名比对）
    pub existing: Option<Entity>,
    /// 这部作品已经有这个标签了
    pub linked: bool,
    /// 在跳过清单里
    pub skipped: bool,
    pub checked: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Proposal {
    pub item_id: i64,
    pub gallery_id: String,
    pub pages: Option<i64>,
    pub titles: Vec<ProposedTitle>,
    pub entities: Vec<ProposedEntity>,
}

/// nhentai 的种类 → 这里的种类、新建时名称用的语言
fn map_type(nh_type: &str) -> Option<(&'static str, &'static str)> {
    match nh_type {
        "artist" => Some(("author", "ja-Latn")),
        "group" => Some(("group", "ja-Latn")), // 社团（用户决定 2026-12-11：和作者分开）
        "parody" => Some(("parody", "en")),
        "character" => Some(("character", "ja-Latn")),
        "tag" => Some(("tag", "en")),
        _ => None, // language、category 不要
    }
}

fn kind_order(kind: &str) -> usize {
    ["author", "group", "parody", "character", "tag"].iter().position(|k| *k == kind).unwrap_or(9)
}

/// 和现在的资料比对，做成「建议」
pub fn propose(conn: &Connection, item_id: i64, gallery: &Gallery, prefs: &FetchPrefs) -> AppResult<Proposal> {
    let scope: String = conn.query_row("SELECT kind FROM item WHERE id = ?1", [item_id], |r| r.get(0)).map_err(|_| msg("找不到这个作品"))?;
    let current: HashMap<String, Title> = catalog::item_titles(conn, item_id)?.into_iter().map(|t| (t.lang.clone(), t)).collect();
    let mut titles = Vec::new();
    // 标题直接用网站上的完整写法（带 [社团 (作者)]、[中国翻訳]、[DL版] 这些括号；用户决定，2026-12-11）：
    // 日文大标题 → 日文；英文大标题 → 罗马字（nhentai 的英文标题大多是罗马字）
    let english = if gallery.title_english.trim().is_empty() { gallery.title_pretty.trim() } else { gallery.title_english.trim() };
    for (lang, fetched) in [("ja", gallery.title_japanese.trim().to_owned()), ("ja-Latn", english.to_owned())] {
        if fetched.is_empty() {
            continue;
        }
        let now = current.get(lang);
        if now.is_some_and(|t| t.value == fetched) {
            continue; // 一样就不用列
        }
        // 现在是空的、自动生成的、或是以前存的「去掉括号的简短版」→ 默认勾（换成完整的）；
        // 其他不一样的是冲突，默认不勾
        let checked = now.is_none_or(|t| t.is_auto || t.value == clean_title(&fetched) || t.value == gallery.title_pretty.trim());
        titles.push(ProposedTitle { lang: lang.to_owned(), current: now.map(|t| t.value.clone()), fetched, checked });
    }
    // 中文：英文标题「|」后面汉化组加的中文名。原本没有中文才默认勾
    if let Some(zh) = catalog::zh_from_english(english) {
        let now = current.get("zh");
        if now.is_none_or(|t| t.value != zh) {
            titles.push(ProposedTitle { lang: "zh".into(), current: now.map(|t| t.value.clone()), fetched: zh, checked: now.is_none() });
        }
    }

    let linked_ids: Vec<i64> = catalog::item_entities(conn, item_id)?.into_iter().map(|e| e.id).collect();
    let skip: Vec<String> = prefs.skip_tags.iter().map(|s| norm(s)).collect();
    let mut entities: Vec<ProposedEntity> = Vec::new();
    for (nh_type, name) in &gallery.tags {
        let Some((kind, _)) = map_type(nh_type) else { continue };
        let zh = if nh_type == "parody" && name == "original" { Some("原创") } else if kind == "tag" { tag_zh(name) } else { None };
        // 同种类、同名的只列一次（社团和作者同名的是两种，各列一次：作者照旧、另外建一个社团）
        if entities.iter().any(|e| e.kind == kind && norm(&e.name) == norm(name)) {
            continue;
        }
        let existing_id = catalog::find_entity(conn, &scope, kind, name)?
            .or(match zh {
                Some(z) => catalog::find_entity(conn, &scope, kind, z)?,
                None => None,
            });
        let existing = existing_id.map(|id| catalog::get_entity(conn, id)).transpose()?;
        let linked = existing_id.is_some_and(|id| linked_ids.contains(&id));
        let skipped = kind == "tag" && skip.contains(&norm(name));
        entities.push(ProposedEntity {
            kind: kind.to_owned(),
            name: name.clone(),
            nh_type: nh_type.clone(),
            zh: zh.map(str::to_owned),
            existing,
            linked,
            skipped,
            checked: !linked && !skipped,
        });
    }
    pair_with_existing(conn, item_id, &mut entities)?;
    entities.sort_by_key(|e| (kind_order(&e.kind), e.skipped, e.linked));
    Ok(Proposal { item_id, gallery_id: gallery.id.clone(), pages: gallery.pages, titles, entities })
}

/// 名字对不上、但其实是同一个：例如这部作品从文件夹来的「葬送的福利连」，抓到的是 `sousou no frieren`。
///
/// 规则：同一种类里，抓到的「对不上的」只有一个、这部作品原本有的「没被对上的」也只有一个 → 当成同一个，
/// 连到原本那个（套用时会把英文名记成它的名称，以后直接认得）。
/// 标签不这样猜（一部作品的标签很多，猜错的机会太大）
fn pair_with_existing(conn: &Connection, item_id: i64, entities: &mut [ProposedEntity]) -> AppResult<()> {
    let linked = catalog::item_entities(conn, item_id)?;
    for kind in ["author", "group", "parody", "series", "character"] {
        let matched: Vec<i64> = entities.iter().filter_map(|e| e.existing.as_ref().map(|x| x.id)).collect();
        let leftover: Vec<&Entity> = linked.iter().filter(|e| e.kind == kind && !matched.contains(&e.id)).collect();
        let unmatched: Vec<usize> =
            entities.iter().enumerate().filter(|(_, e)| e.kind == kind && e.existing.is_none() && !e.skipped).map(|(i, _)| i).collect();
        if let ([old], [i]) = (leftover.as_slice(), unmatched.as_slice()) {
            let e = &mut entities[*i];
            e.existing = Some((*old).clone());
            // 已经连着了，但要让它「被套用」一次，才会把英文名记进去
            e.linked = false;
            e.checked = true;
            e.zh = None;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- 套用

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyEntity {
    pub kind: String,
    /// nhentai 的原名
    pub name: String,
    /// 新建时的中文名（使用者在对比画面可以改）
    pub zh: Option<String>,
    /// 要连到的现有标签；None = 新建
    pub entity_id: Option<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyInput {
    /// 勾了的标题（会盖掉同语言的现有标题）
    pub titles: Vec<Title>,
    pub entities: Vec<ApplyEntity>,
}

fn lang_for(kind: &str) -> &'static str {
    match kind {
        "author" | "group" | "character" => "ja-Latn",
        _ => "en",
    }
}

/// 套用使用者勾的项目。回传改了几处
pub fn apply(conn: &Connection, item_id: i64, input: ApplyInput) -> AppResult<usize> {
    let scope: String = conn.query_row("SELECT kind FROM item WHERE id = ?1", [item_id], |r| r.get(0)).map_err(|_| msg("找不到这个作品"))?;
    let tx = conn.unchecked_transaction()?;
    let mut changed = 0;
    if !input.titles.is_empty() {
        // 只换掉勾了的那几个语言，其他照旧
        let mut titles: Vec<Title> = catalog::item_titles(&tx, item_id)?
            .into_iter()
            .filter(|t| !input.titles.iter().any(|n| n.lang == t.lang))
            .map(|t| Title { is_auto: t.is_auto && t.lang == "ja-Latn", ..t })
            .collect();
        changed += input.titles.len();
        // 网站上的第一个标题（英文大标题）写进来了 → 顶部就显示它
        titles.extend(input.titles.into_iter().map(|t| Title { is_auto: false, ..t }));
        catalog::save_item_titles(&tx, item_id, titles)?;
    }
    for e in input.entities {
        catalog::check_kind(&e.kind)?;
        let zh = e.zh.as_deref().map(str::trim).filter(|z| !z.is_empty());
        let id = match e.entity_id {
            Some(id) => {
                remember_name(&tx, id, &e.kind, &e.name)?;
                id
            }
            None => match catalog::find_entity(&tx, &scope, &e.kind, &e.name)? {
                Some(id) => id,
                None => {
                    let mut names = vec![NameInput { lang: Some(lang_for(&e.kind).into()), value: e.name.clone(), is_alias: false, is_auto: false }];
                    if let Some(z) = zh {
                        names.push(NameInput { lang: Some("zh".into()), value: z.to_owned(), is_alias: false, is_auto: false });
                    }
                    catalog::create_entity(&tx, &scope, &e.kind, names)?
                }
            },
        };
        changed += tx.execute("INSERT OR IGNORE INTO item_entity (item_id, entity_id) VALUES (?1, ?2)", [item_id, id])?;
    }
    tx.commit()?;
    Ok(changed)
}

/// 连到一个现有标签时，把 nhentai 的原名记成它的名称（英文没填就当英文名，否则当别名），
/// 下次抓到同一个名字就直接认得
fn remember_name(conn: &Connection, entity_id: i64, kind: &str, name: &str) -> AppResult<()> {
    let known: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM entity_name WHERE entity_id = ?1 AND value_norm = ?2)",
        params![entity_id, norm(name)],
        |r| r.get(0),
    )?;
    if known {
        return Ok(());
    }
    let lang = lang_for(kind);
    let lang_taken: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM entity_name WHERE entity_id = ?1 AND lang = ?2 AND is_alias = 0)",
        params![entity_id, lang],
        |r| r.get(0),
    )?;
    conn.execute(
        "INSERT INTO entity_name (entity_id, lang, value, value_norm, is_auto, is_alias) VALUES (?1, ?2, ?3, ?4, 0, ?5)",
        params![entity_id, if lang_taken { None } else { Some(lang) }, name, norm(name), lang_taken],
    )?;
    Ok(())
}

/// 批量抓取用：不问使用者，照「建议」默认勾的套用（只补空的、跳过清单不要、不覆盖）
pub fn auto_apply(conn: &Connection, proposal: &Proposal) -> AppResult<usize> {
    let titles = proposal
        .titles
        .iter()
        .filter(|t| t.checked)
        .map(|t| Title { lang: t.lang.clone(), value: t.fetched.clone(), is_auto: false, ..Default::default() })
        .collect();
    let entities = proposal
        .entities
        .iter()
        .filter(|e| e.checked)
        .map(|e| ApplyEntity { kind: e.kind.clone(), name: e.name.clone(), zh: e.zh.clone(), entity_id: e.existing.as_ref().map(|x| x.id) })
        .collect();
    apply(conn, proposal.item_id, ApplyInput { titles, entities })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_titles() {
        assert_eq!(
            clean_title("[江森うき] 富豪一族のムコ 〜妻以外全員オレの女〜 第1話 (COMIC クリベロン DUMA 2022年5月号 Vol.36) [中国翻訳]"),
            "富豪一族のムコ 〜妻以外全員オレの女〜 第1話"
        );
        assert_eq!(clean_title("(C99) [サークル (作者)] タイトル (オリジナル) [中国翻訳] [DL版]"), "タイトル");
        assert_eq!(clean_title("普通の題名"), "普通の題名");
    }

    #[test]
    fn mapping_table_loads() {
        assert_eq!(tag_zh("netorare"), Some("NTR"));
        assert_eq!(tag_zh("big breasts"), Some("巨乳"));
        assert_eq!(tag_zh("_说明"), None);
    }
}
