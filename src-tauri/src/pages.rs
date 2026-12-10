//! 漫画页面：一部漫画可以是「图片文件夹」或「zip / cbz 压缩包」，这里把两种统一成
//! 「排好序的页面列表 + 读第 n 页」。压缩包**不解压**，直接从里面读那一页。

use std::cmp::Ordering;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::error::{msg, AppResult};

pub const IMAGE_EXTS: &[&str] = &["jpg", "jpeg", "png", "webp", "gif", "bmp", "avif"];
pub const ARCHIVE_EXTS: &[&str] = &["zip", "cbz"];

/// 小写的扩展名（没有的话是空字符串）
pub fn ext_of(name: &str) -> String {
    Path::new(name).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

pub fn is_image(name: &str) -> bool {
    IMAGE_EXTS.contains(&ext_of(name).as_str())
}

pub fn image_mime(name: &str) -> &'static str {
    match ext_of(name).as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "avif" => "image/avif",
        _ => "application/octet-stream",
    }
}

/// 「自然排序」：`2.jpg` 排在 `10.jpg` 前面（普通字符串排序会把 10 排在 2 前面）。
/// 把名字切成「数字段」和「非数字段」，数字段按数值比，其余按小写字母比。
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a, b);
    loop {
        match (a.is_empty(), b.is_empty()) {
            (true, true) => return Ordering::Equal,
            (true, false) => return Ordering::Less,
            (false, true) => return Ordering::Greater,
            _ => {}
        }
        let (a_chunk, a_rest) = split_chunk(a);
        let (b_chunk, b_rest) = split_chunk(b);
        let a_digit = a_chunk.starts_with(|c: char| c.is_ascii_digit());
        let b_digit = b_chunk.starts_with(|c: char| c.is_ascii_digit());
        let ord = if a_digit && b_digit {
            // 去掉前导 0 再比：先比位数，位数一样再逐字比（不会溢出，多长的数字都行）
            let (x, y) = (a_chunk.trim_start_matches('0'), b_chunk.trim_start_matches('0'));
            x.len().cmp(&y.len()).then_with(|| x.cmp(y))
        } else {
            a_chunk.to_lowercase().cmp(&b_chunk.to_lowercase())
        };
        if ord != Ordering::Equal {
            return ord;
        }
        a = a_rest;
        b = b_rest;
    }
}

/// 切出开头的一段：连续的数字，或连续的非数字
fn split_chunk(s: &str) -> (&str, &str) {
    let digit = s.starts_with(|c: char| c.is_ascii_digit());
    let end = s.find(|c: char| c.is_ascii_digit() != digit).unwrap_or(s.len());
    s.split_at(end)
}

/// 一部漫画放在哪里
pub enum MangaSource {
    Folder(PathBuf),
    Archive(PathBuf),
}

impl MangaSource {
    pub fn new(path: PathBuf, format: &str) -> Self {
        if format == "folder" { Self::Folder(path) } else { Self::Archive(path) }
    }

    /// 排好序的页面名称（文件夹里的文件名，或压缩包里的条目名）
    pub fn list_pages(&self) -> AppResult<Vec<String>> {
        let mut names: Vec<String> = match self {
            Self::Folder(dir) => std::fs::read_dir(dir)?
                .flatten()
                .filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false))
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| is_image(n))
                .collect(),
            Self::Archive(file) => {
                let archive = zip::ZipArchive::new(File::open(file)?)?;
                // 注意：没标 UTF-8 的日文文件名会被当成 CP437 解成乱码（ModShelf 遇过）。
                // 现在只拿来排序和读取，乱码也读得到；显示文件名时再处理。
                archive
                    .file_names()
                    .filter(|n| !n.ends_with('/') && is_image(n) && !n.starts_with("__MACOSX"))
                    .map(str::to_owned)
                    .collect()
            }
        };
        names.sort_by(|a, b| natural_cmp(a, b));
        Ok(names)
    }

    /// 读第 `index` 页（从 0 开始），回传图片内容和它的 MIME 类型
    pub fn read_page(&self, index: usize) -> AppResult<(Vec<u8>, &'static str)> {
        let names = self.list_pages()?;
        let name = names.get(index).ok_or_else(|| msg(format!("没有第 {} 页", index + 1)))?;
        self.read_named(name)
    }

    /// 按名称读一页（页面列表已经有了的时候用，不用再列一次文件夹 / 压缩包）
    pub fn read_named(&self, name: &str) -> AppResult<(Vec<u8>, &'static str)> {
        let bytes = match self {
            Self::Folder(dir) => std::fs::read(dir.join(name))?,
            Self::Archive(file) => {
                let mut archive = zip::ZipArchive::new(File::open(file)?)?;
                let mut entry = archive.by_name(name)?;
                let mut bytes = Vec::with_capacity(entry.size() as usize);
                entry.read_to_end(&mut bytes)?;
                bytes
            }
        };
        Ok((bytes, image_mime(name)))
    }
}

#[cfg(test)]
mod tests {
    use super::natural_cmp;
    use std::cmp::Ordering::*;

    #[test]
    fn natural_order() {
        assert_eq!(natural_cmp("2.jpg", "10.jpg"), Less);
        assert_eq!(natural_cmp("page010.jpg", "page9.jpg"), Greater);
        assert_eq!(natural_cmp("A1", "a1"), Equal);
        assert_eq!(natural_cmp("001", "1"), Equal);
        assert_eq!(natural_cmp("1", "1a"), Less);
    }
}
