//! 来源与编号（交接说明「来源与编号」）：每部作品可以有好几个来源（网站 + 编号 + 网址 + 下载日期）。
//!
//! - 贴网址自动认出网站和编号（[`parse`]）：nhentai、包子漫画、视频番号
//! - 同网站同编号已经有别的作品用了 → 提示可能重复（不挡，让使用者决定）
//! - 网站本身是 kind = site 的标签（漫画、视频各一份，跟其他标签一样分开）

use rusqlite::{params, Connection};
use serde::Serialize;

use crate::catalog;
use crate::error::{msg, now_s, AppResult};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ParsedSource {
    /// 网站名称（nhentai / 包子漫画 / 番号）
    pub site: String,
    pub external_id: String,
    pub url: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceInfo {
    pub id: i64,
    pub site: String,
    pub external_id: String,
    pub url: Option<String>,
    pub downloaded_at: Option<i64>,
}

/// 网址里 `marker` 后面那一段（到下一个 / ? # 为止）
fn segment_after<'a>(text: &'a str, marker: &str) -> Option<&'a str> {
    let start = text.find(marker)? + marker.len();
    let rest = &text[start..];
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    Some(&rest[..end]).filter(|s| !s.is_empty())
}

/// 视频番号：2–6 个英文字母 + 可有可无的 - + 2–5 位数字（ABC-123、abc123、FC2-PPV-1234567 不算）
fn video_code(text: &str) -> Option<String> {
    let t = text.trim().trim_matches(|c: char| c == '[' || c == ']');
    let letters: String = t.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
    let rest = t[letters.len()..].trim_start_matches('-');
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    let tail = &rest[digits.len()..];
    ((2..=6).contains(&letters.len()) && (2..=5).contains(&digits.len()) && (tail.is_empty() || !tail.starts_with(|c: char| c.is_ascii_alphanumeric())))
        .then(|| format!("{}-{}", letters.to_uppercase(), digits))
}

/// 认出网站和编号。`kind` 是作品是漫画还是视频（只有数字时，漫画当 nhentai 编号）
pub fn parse(input: &str, kind: &str) -> Option<ParsedSource> {
    let text = input.trim();
    let lower = text.to_lowercase();
    if lower.contains("nhentai.") {
        let id = segment_after(&lower, "/g/")?;
        return id.bytes().all(|b| b.is_ascii_digit()).then(|| nhentai(id));
    }
    if lower.contains("baozimh.") {
        let slug = segment_after(text, "/comic/")?;
        return Some(ParsedSource {
            site: "包子漫画".into(),
            external_id: slug.to_owned(),
            url: Some(format!("https://www.baozimh.com/comic/{slug}")),
        });
    }
    let bare = text.trim_start_matches('#');
    if kind == "manga" && (3..=7).contains(&bare.len()) && bare.bytes().all(|b| b.is_ascii_digit()) {
        return Some(nhentai(bare));
    }
    if kind == "video" {
        // 视频网站的网址：取最后一段里的番号（…/abc-123）
        let last = text.trim_end_matches('/').rsplit('/').next().unwrap_or(text);
        if let Some(code) = video_code(last) {
            let url = text.starts_with("http").then(|| text.to_owned());
            return Some(ParsedSource { site: "番号".into(), external_id: code, url });
        }
    }
    None
}

fn nhentai(id: &str) -> ParsedSource {
    ParsedSource { site: "nhentai".into(), external_id: id.to_owned(), url: Some(format!("https://nhentai.net/g/{id}/")) }
}

pub fn list(conn: &Connection, item_id: i64) -> AppResult<Vec<SourceInfo>> {
    let mut stmt = conn.prepare(
        "SELECT s.id, COALESCE((SELECT value FROM entity_name WHERE entity_id = s.site_entity_id ORDER BY is_alias LIMIT 1), '来源'),
                s.external_id, s.url, s.downloaded_at
         FROM source s WHERE s.item_id = ?1 ORDER BY s.id",
    )?;
    let rows = stmt.query_map([item_id], |r| {
        Ok(SourceInfo { id: r.get(0)?, site: r.get(1)?, external_id: r.get(2)?, url: r.get(3)?, downloaded_at: r.get(4)? })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// 加一个来源。回传新来源的 id，和「同网站同编号」的其他作品（可能重复）
pub fn add(conn: &Connection, item_id: i64, parsed: &ParsedSource) -> AppResult<(i64, Vec<i64>)> {
    let kind: String = conn.query_row("SELECT kind FROM item WHERE id = ?1", [item_id], |r| r.get(0)).map_err(|_| msg("找不到这个作品"))?;
    let (site_id, _) = catalog::find_or_create(conn, &kind, "site", &parsed.site, "en")?;
    let exists: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM source WHERE item_id = ?1 AND site_entity_id = ?2 AND external_id = ?3)",
        params![item_id, site_id, parsed.external_id],
        |r| r.get(0),
    )?;
    if exists {
        return Err(msg(format!("已经有 {} #{} 了", parsed.site, parsed.external_id)));
    }
    conn.execute(
        "INSERT INTO source (item_id, site_entity_id, external_id, url, downloaded_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![item_id, site_id, parsed.external_id, parsed.url, now_s()],
    )?;
    let id = conn.last_insert_rowid();
    let dups: Vec<i64> = {
        let mut stmt = conn.prepare(
            "SELECT DISTINCT item_id FROM source WHERE site_entity_id = ?1 AND external_id = ?2 AND item_id <> ?3",
        )?;
        let rows = stmt.query_map(params![site_id, parsed.external_id, item_id], |r| r.get(0))?;
        rows.collect::<Result<_, _>>()?
    };
    Ok((id, dups))
}

pub fn remove(conn: &Connection, id: i64) -> AppResult<()> {
    conn.execute("DELETE FROM source WHERE id = ?1", [id])?;
    Ok(())
}

/// 扫描时用：名字开头有编号（`#123456 标题`）就记成 nhentai 来源（已经有就不动）
pub fn ensure_from_name(conn: &Connection, item_id: i64, kind: &str, name: &str) -> AppResult<bool> {
    if kind != "manga" {
        return Ok(false);
    }
    let Some(number) = crate::folder_tags::leading_number(name) else { return Ok(false) };
    let (site_id, _) = catalog::find_or_create(conn, kind, "site", "nhentai", "en")?;
    let n = conn.execute(
        "INSERT INTO source (item_id, site_entity_id, external_id, url, downloaded_at)
         SELECT ?1, ?2, ?3, ?4, NULL
         WHERE NOT EXISTS (SELECT 1 FROM source WHERE item_id = ?1 AND site_entity_id = ?2 AND external_id = ?3)",
        params![item_id, site_id, number, format!("https://nhentai.net/g/{number}/")],
    )?;
    Ok(n > 0)
}

/// 这部作品的 nhentai 编号（抓资料用）
pub fn nhentai_id(conn: &Connection, item_id: i64) -> AppResult<Option<String>> {
    Ok(list(conn, item_id)?.into_iter().find(|s| s.site == "nhentai").map(|s| s.external_id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_sources() {
        assert_eq!(parse("https://nhentai.net/g/401909/", "manga").unwrap().external_id, "401909");
        assert_eq!(parse("nhentai.net/g/401909/3/", "manga").unwrap().external_id, "401909");
        assert_eq!(parse("#123456", "manga").unwrap().site, "nhentai");
        assert_eq!(parse("123456", "video"), None, "视频的纯数字不当 nhentai");
        let bz = parse("https://www.baozimh.com/comic/yaoshenji-tanzhou?from=x", "manga").unwrap();
        assert_eq!((bz.site.as_str(), bz.external_id.as_str()), ("包子漫画", "yaoshenji-tanzhou"));
        assert_eq!(parse("abc-123", "video").unwrap().external_id, "ABC-123");
        assert_eq!(parse("https://missav.ws/cn/sone-456", "video").unwrap().external_id, "SONE-456");
        assert_eq!(parse("随便一句话", "manga"), None);
    }
}

/// 记下抓资料的结果（成功：时间、清掉错误；失败：错误原因）
pub fn mark_fetch(conn: &Connection, item_id: i64, result: Result<(), &str>) -> AppResult<()> {
    match result {
        Ok(()) => conn.execute(
            "UPDATE source SET fetched_at = ?1, fetch_error = NULL
             WHERE item_id = ?2 AND site_entity_id IN (SELECT entity_id FROM entity_name WHERE value = 'nhentai')",
            params![now_s(), item_id],
        )?,
        Err(e) => conn.execute(
            "UPDATE source SET fetch_error = ?1
             WHERE item_id = ?2 AND site_entity_id IN (SELECT entity_id FROM entity_name WHERE value = 'nhentai')",
            params![e, item_id],
        )?,
    };
    Ok(())
}

/// 一部作品的抓取状态（首页「还没抓到资料的」每张卡片下面写的原因）
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FetchStatus {
    pub item_id: i64,
    /// 没有 nhentai 编号
    pub no_id: bool,
    pub fetched_at: Option<i64>,
    pub error: Option<String>,
}

pub fn fetch_status(conn: &Connection, item_ids: &[i64]) -> AppResult<Vec<FetchStatus>> {
    let mut out = Vec::new();
    for &item_id in item_ids {
        let row: Option<(Option<i64>, Option<String>)> = conn
            .query_row(
                "SELECT s.fetched_at, s.fetch_error FROM source s
                 WHERE s.item_id = ?1 AND s.site_entity_id IN (SELECT entity_id FROM entity_name WHERE value = 'nhentai')
                 ORDER BY s.fetched_at DESC LIMIT 1",
                [item_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .ok();
        out.push(match row {
            Some((fetched_at, error)) => FetchStatus { item_id, no_id: false, fetched_at, error },
            None => FetchStatus { item_id, no_id: true, fetched_at: None, error: None },
        });
    }
    Ok(out)
}
