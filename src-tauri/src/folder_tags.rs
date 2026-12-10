//! 从文件夹名生成标签（用户决定在 M4 一起做，2026-12-10）。
//!
//! 旧的收藏是按文件夹分类的（交接说明第 8 节）：`作者系列/某作者/作品`、`动漫系列/某动漫/作品`……
//! 这些路径本身就是分类资料。这里**只读路径**，把它们变成作者 / 系列 / 角色 / 标签，
//! 不搬、不改任何文件。可以重复执行：已经有的不会再加一次。
//!
//! 分类文件夹（作者系列 / 动漫系列 / 标签系列）**在路径的哪一层都可以**：
//! 加进来的是 `E:\Seed`（路径是 `nhentai漫画/作者系列/…`）或 `E:\Seed\nhentai漫画` 都认得。
//!
//! | 分类文件夹 | 它的下一层 | 再下面的每一层（到作品之前） |
//! | --- | --- | --- |
//! | `作者系列` | 作者 | 系列 |
//! | `动漫系列` | 作品（出自哪部动漫 / 游戏） | 角色 |
//! | `标签系列` | 标签 | 系列 |
//! | 其他（`Other` 等） | — | — |
//!
//! 作品名开头是 `#123456` 或 `123456 `（5–7 位数字）的，记成 nhentai 的编号。

use rusqlite::{params, Connection};
use serde::Serialize;

use crate::catalog;
use crate::error::{msg, AppResult};
use crate::names::guess_lang;

/// 第一层文件夹名 → (第二层是什么, 再下面是什么, 第二层是英文字母时当成哪种语言)
const RULES: &[(&str, &str, &str, &str)] = &[
    ("作者系列", "author", "series", "ja-Latn"),
    ("动漫系列", "parody", "character", "en"),
    ("标签系列", "tag", "series", "en"),
];

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderTagResult {
    /// 看了几部作品
    pub items: usize,
    /// 新建了几个作者 / 系列 / 标签……
    pub entities_created: usize,
    /// 作品和标签之间新连了几条
    pub links_added: usize,
    /// 新记下几个 nhentai 编号
    pub sources_added: usize,
}

/// 作品名开头的编号：`#123456 标题`、`123456 标题`
pub fn leading_number(name: &str) -> Option<&str> {
    let rest = name.trim_start().trim_start_matches('#');
    let digits = rest.split(|c: char| !c.is_ascii_digit()).next()?;
    let after = &rest[digits.len()..];
    ((5..=7).contains(&digits.len()) && (after.is_empty() || after.starts_with([' ', '　', '_', '-']))).then_some(digits)
}

pub fn import(conn: &Connection, dir_id: i64) -> AppResult<FolderTagResult> {
    let (volume_id, dir_rel, scope): (i64, String, String) = conn
        .query_row("SELECT volume_id, rel_path, kind FROM library_dir WHERE id = ?1", [dir_id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
        .map_err(|_| msg("找不到这个目录"))?;
    let items: Vec<(i64, String, String)> = {
        let mut stmt = conn.prepare(
            "SELECT id, rel_path, name FROM item
             WHERE volume_id = ?1 AND kind = ?3 AND hidden = 0
               AND (?2 = '' OR substr(rel_path, 1, length(?2) + 1) = ?2 || '/')",
        )?;
        // 只看这个目录的那一种（漫画目录底下另外加了视频目录时，视频不算）
        let rows = stmt.query_map(params![volume_id, dir_rel, scope], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        rows.collect::<Result<_, _>>()?
    };

    let tx = conn.unchecked_transaction()?;
    let mut result = FolderTagResult { items: items.len(), ..Default::default() };
    let mut site: Option<i64> = None;

    for (item_id, rel, name) in &items {
        // 相对加入的目录的路径，拆成一层一层；最后一段是作品自己，不算
        let inside = if dir_rel.is_empty() { rel.as_str() } else { rel.get(dir_rel.len() + 1..).unwrap_or_default() };
        let segs: Vec<&str> = inside.split('/').collect();
        let folders = &segs[..segs.len().saturating_sub(1)];

        // 找分类文件夹在哪一层（例如 nhentai漫画/作者系列/… 的第 2 层），从那里往下套规则
        let found = folders.iter().enumerate().find_map(|(at, f)| RULES.iter().find(|r| r.0 == *f).map(|rule| (at, rule)));
        if let Some((at, (_, first_kind, deeper_kind, latin))) = found {
            let below = &folders[at + 1..];
            let mut wanted: Vec<(&str, &str, &str)> = Vec::new();
            if let Some(second) = below.first() {
                wanted.push((first_kind, second, guess_lang(second, latin)));
            }
            for deeper in below.iter().skip(1) {
                wanted.push((deeper_kind, deeper, guess_lang(deeper, "en")));
            }
            for (kind, value, lang) in wanted {
                let (entity_id, created) = catalog::find_or_create(&tx, &scope, kind, value.trim(), lang)?;
                result.entities_created += usize::from(created);
                result.links_added +=
                    tx.execute("INSERT OR IGNORE INTO item_entity (item_id, entity_id) VALUES (?1, ?2)", [item_id, &entity_id])?;
            }
        }

        if let Some(number) = leading_number(name) {
            let site_id = match site {
                Some(id) => id,
                None => {
                    let (id, created) = catalog::find_or_create(&tx, &scope, "site", "nhentai", "en")?;
                    result.entities_created += usize::from(created);
                    site = Some(id);
                    id
                }
            };
            let exists: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM source WHERE item_id = ?1 AND site_entity_id = ?2 AND external_id = ?3)",
                params![item_id, site_id, number],
                |r| r.get(0),
            )?;
            if !exists {
                tx.execute(
                    "INSERT INTO source (item_id, site_entity_id, external_id, url, downloaded_at) VALUES (?1, ?2, ?3, ?4, NULL)",
                    params![item_id, site_id, number, format!("https://nhentai.net/g/{number}/")],
                )?;
                result.sources_added += 1;
            }
        }
    }
    tx.commit()?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::leading_number;

    #[test]
    fn numbers() {
        assert_eq!(leading_number("#388591 Hypnosis Quest"), Some("388591"));
        assert_eq!(leading_number("491201 [Another Story] Fallen"), Some("491201"));
        assert_eq!(leading_number("2024 年的作品"), None, "4 位数字不算");
        assert_eq!(leading_number("淫モラル・ゲームマスター 第4話"), None);
        assert_eq!(leading_number("12345678 太长"), None);
    }
}
