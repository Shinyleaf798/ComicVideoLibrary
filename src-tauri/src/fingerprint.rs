//! 指纹：认出「同一个作品」，不管它被搬到哪里、改成什么名字。
//!
//! 算整个文件太慢（HDD 上一个 4 GB 视频要读几十秒），所以只算
//! **文件大小 + 头 1 MB + 尾 1 MB** 的 xxh3（128 位）。
//! 大小和头尾都一样、中间却不同的两个文件，实际上几乎不会遇到。

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use xxhash_rust::xxh3::Xxh3;

const CHUNK: u64 = 1024 * 1024;

/// 单一文件（视频、zip、cbz）的指纹，顺便回传文件大小
pub fn of_file(path: &Path) -> io::Result<(String, u64)> {
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    let mut hasher = Xxh3::new();
    hasher.update(b"file");
    hasher.update(&size.to_le_bytes());
    hash_head_tail(&mut file, size, &mut hasher)?;
    Ok((format!("{:032x}", hasher.digest128()), size))
}

/// 图片文件夹的指纹：所有页面的「文件名 + 大小」（已排好序）+ 第一页的头尾。
/// 以后转成 cbz 指纹会变，那是预期的：转换脚本会记下新旧对应关系。
pub fn of_folder(pages: &[(PathBuf, u64)]) -> io::Result<(String, u64)> {
    let mut hasher = Xxh3::new();
    hasher.update(b"folder");
    let mut total = 0u64;
    for (path, size) in pages {
        let name = path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
        hasher.update(name.as_bytes());
        hasher.update(&size.to_le_bytes());
        total += size;
    }
    if let Some((first, size)) = pages.first() {
        let mut file = File::open(first)?;
        hash_head_tail(&mut file, *size, &mut hasher)?;
    }
    Ok((format!("{:032x}", hasher.digest128()), total))
}

fn hash_head_tail(file: &mut File, size: u64, hasher: &mut Xxh3) -> io::Result<()> {
    let head_len = size.min(CHUNK);
    let mut buf = vec![0u8; head_len as usize];
    file.read_exact(&mut buf)?;
    hasher.update(&buf);
    if size > CHUNK {
        // 文件不到 2 MB 时头尾会重叠，从头的结尾开始读，不要重复算
        let tail_start = (size - CHUNK).max(CHUNK);
        file.seek(SeekFrom::Start(tail_start))?;
        buf.resize((size - tail_start) as usize, 0);
        file.read_exact(&mut buf)?;
        hasher.update(&buf);
    }
    Ok(())
}
