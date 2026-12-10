//! 名称：搜索用的「统一写法」和自动生成罗马字（交接说明第 4 节「搜索与筛选」）。
//!
//! ## 统一写法（[`norm`]）
//! 存进数据库的 `value_norm` 和使用者打的搜索词都先变成统一写法再比，所以这些都算一样：
//!
//! | 规则 | 例子 |
//! | --- | --- |
//! | 全角 / 半角、大小写 | `ＡＢＣ` = `abc` |
//! | 片假名 / 平假名 | `ミク` = `みく` |
//! | 去长音符号 | `ō` → `o` |
//! | 长音写法 | `ou` / `oo` → `o`、`uu` → `u` |
//! | 罗马字拼法（用户决定，2026-12-10） | `shi` = `si`、`chi` = `ti`、`tsu` = `tu`、`fu` = `hu`、`ji` = `zi`、`sha` = `sya` … |
//! | 空格和标点都拿掉 | `hatsune miku` → `hatunemiku` |
//!
//! 「人名不管顺序」在搜索那边做：搜索词按空格拆开，每一段都要出现在同一个名称里（[`query_tokens`]）。
//!
//! ## 自动罗马字（[`romaji_of`]）
//! 日文名用 lindera（内嵌 IPADIC 词典）分词，取每个词的读音（片假名），再用 wana_kana 转罗马字。
//! 人名的汉字读音常常猜错，所以界面上标「自动生成 · 可修改」（`is_auto = 1`），改过的就不会被覆盖。

use std::borrow::Cow;
use std::sync::OnceLock;

use lindera::dictionary::load_dictionary;
use lindera::mode::Mode;
use lindera::segmenter::Segmenter;
use unicode_normalization::UnicodeNormalization;
use wana_kana::ConvertJapanese;

/// 名称的语言
pub const LANGS: &[&str] = &["zh", "ja", "en", "ja-Latn"];

fn is_kana(c: char) -> bool {
    matches!(c, '\u{3041}'..='\u{3096}' | '\u{30A1}'..='\u{30FA}' | 'ー')
}

fn is_han(c: char) -> bool {
    matches!(c, '\u{4E00}'..='\u{9FFF}' | '\u{3400}'..='\u{4DBF}' | '\u{F900}'..='\u{FAFF}' | '々')
}

pub fn has_kana(s: &str) -> bool {
    s.chars().any(is_kana)
}

pub fn has_han(s: &str) -> bool {
    s.chars().any(is_han)
}

/// 统一写法（搜索键）。规则见模块说明
pub fn norm(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.nfkc().flat_map(char::to_lowercase) {
        // 片假名 → 平假名（ァ..ヶ 和 ぁ..ゖ 差 0x60）
        let c = if ('\u{30A1}'..='\u{30F6}').contains(&c) { char::from_u32(c as u32 - 0x60).unwrap_or(c) } else { c };
        // 拉丁字母去掉附加符号（ō → o、é → e）。只对拉丁字母做：日文的濁点（が = か + ゛）不能拆
        let base = c.nfd().next().unwrap_or(c);
        let c = if base.is_ascii_alphabetic() { base } else { c };
        // 空格、标点、符号都不要（字母、数字、汉字、假名、长音ー留下）
        if c.is_alphanumeric() {
            out.push(c);
        }
    }
    romaji_canon(&out)
}

/// 罗马字拼法统一成同一种（训令式那边），再去掉长音写法。
/// 只会动到拉丁字母；英文单字也会被一起换掉，但存的和搜的换法一样，照样对得上。
fn romaji_canon(s: &str) -> String {
    if !s.bytes().any(|b| b.is_ascii_alphabetic()) {
        return s.to_owned();
    }
    let mut t = s.replace("sh", "sy").replace("ch", "ty").replace("ts", "t").replace('j', "zy").replace('f', "h");
    // sy + i = si、ty + i = ti、zy + i = zi
    t = t.replace("syi", "si").replace("tyi", "ti").replace("zyi", "zi");
    // 长音：ou → o、oo → o、uu → u（ooo 这种连续的也要缩成一个）
    loop {
        let next = t.replace("ou", "o").replace("oo", "o").replace("uu", "u");
        if next == t {
            return t;
        }
        t = next;
    }
}

/// 搜索词 → 每一段的统一写法（按空格拆开，人名不管顺序）。
/// 搜索词里有假名的话，另外给一组「转成罗马字」的版本，回传 [原文那组, 罗马字那组]。
pub fn query_tokens(query: &str) -> Vec<Vec<String>> {
    let split = |q: &str| -> Vec<String> { q.split_whitespace().map(norm).filter(|t| !t.is_empty()).collect() };
    let mut groups = vec![split(query)];
    if has_kana(query) {
        let romaji = split(&query.split_whitespace().map(|w| w.to_romaji()).collect::<Vec<_>>().join(" "));
        if !romaji.is_empty() && romaji != groups[0] {
            groups.push(romaji);
        }
    }
    groups.retain(|g| !g.is_empty());
    groups
}

/// 猜一个名称是什么语言（从文件夹名生成标签时用）：
/// 有假名 → 日文；只有汉字 → 中文；拉丁字母 → `latin`（作者名当罗马字，其他当英文，由调用的人决定）
pub fn guess_lang(s: &str, latin: &'static str) -> &'static str {
    if has_kana(s) {
        "ja"
    } else if has_han(s) {
        "zh"
    } else {
        latin
    }
}

// ---------------------------------------------------------------- 自动罗马字

/// 分词器只载入一次（内嵌词典解开要几百毫秒），第一次要用时才载入
fn segmenter() -> Option<&'static Segmenter> {
    static SEGMENTER: OnceLock<Option<Segmenter>> = OnceLock::new();
    SEGMENTER
        .get_or_init(|| {
            let dictionary = load_dictionary("embedded://ipadic").ok()?;
            Some(Segmenter::new(Mode::Normal, dictionary, None))
        })
        .as_ref()
}

/// 日文名 → 罗马字（每个词一段、首字母大写，例如 `初音ミク` → `Hatsune Miku`）。
/// 不是日文（没有假名也没有汉字）回传 None。读不出来的字（词典没有的汉字）会被略过。
pub fn romaji_of(text: &str) -> Option<String> {
    if !has_kana(text) && !has_han(text) {
        return None;
    }
    let mut words: Vec<String> = Vec::new();
    match segmenter() {
        Some(seg) => {
            let mut tokens = seg.segment(Cow::Borrowed(text)).ok()?;
            for token in tokens.iter_mut() {
                let surface = token.surface.as_ref().to_owned();
                // IPADIC 的第 8 栏是读音（片假名）；词典没有的词是 *，就用原文（多半本来就是片假名）
                let reading = token.details().get(7).filter(|r| **r != "*").map(|r| r.to_string()).unwrap_or(surface);
                words.push(reading.as_str().to_romaji());
            }
        }
        // 词典载入失败：至少把假名转掉
        None => words.push(text.to_romaji()),
    }
    let cleaned: Vec<String> = words
        .iter()
        .flat_map(|w| w.split(|c: char| !c.is_ascii_alphanumeric()))
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut chars = w.chars();
            chars.next().map(|first| first.to_ascii_uppercase().to_string() + chars.as_str()).unwrap_or_default()
        })
        .collect();
    (!cleaned.is_empty()).then(|| cleaned.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_after_norm() {
        let same = |a: &str, b: &str| assert_eq!(norm(a), norm(b), "{a} vs {b}");
        same("ＡＢＣ", "abc");
        same("ミク", "みく");
        same("Tōkyō", "tokyo");
        same("toukyou", "tokyo");
        same("ookami", "okami");
        same("yuuki", "yuki");
        same("shinji", "sinzi");
        same("tsukimi", "tukimi");
        same("chihiro", "tihiro");
        same("fuyu", "huyu");
        same("shoujo", "syozyo");
        same("hatsune miku", "Hatsune-Miku");
        // 濁点不能被拆掉
        assert_ne!(norm("が"), norm("か"));
    }

    #[test]
    fn query_order_and_kana() {
        assert_eq!(query_tokens("miku hatsune"), vec![vec![norm("miku"), norm("hatsune")]]);
        let groups = query_tokens("みく");
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[1], vec![norm("miku")]);
    }

    #[test]
    fn romaji_from_japanese() {
        assert_eq!(romaji_of("hello"), None);
        let r = romaji_of("初音ミク").unwrap();
        assert_eq!(norm(&r), norm("hatsune miku"), "{r}");
        let r = romaji_of("東京").unwrap();
        assert_eq!(norm(&r), norm("tokyo"), "{r}");
    }
}
