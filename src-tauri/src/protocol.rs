//! `media` 协议：图片和视频**不经过 IPC**，网页直接用网址读。
//!
//! | 网址（Windows 上是 `http://media.localhost/…`） | 内容 |
//! | --- | --- |
//! | `thumb/{id}` | 封面缩略图（本机 SSD 上的缓存） |
//! | `item/{id}/page/{n}` | 漫画第 n 页（从 1 开始），文件夹或压缩包都行 |
//! | `item/{id}/pagethumb/{n}` | 第 n 页的小缩略图（详情页「全部页面」用，第一次要时才生成） |
//! | `item/{id}/video` | 视频文件，**支持 HTTP Range** |
//! | `sprite/{id}` | 视频悬停预览的雪碧图（12 帧横排）；没有就当场做（硬盘要接着） |
//! | `marker/{id}` | 时间标记的截图 |
//!
//! 安全：网址里只有作品的 id，真正的路径从数据库查 —— 网页没办法借这个协议去读任意文件。
//!
//! ## 为什么一定要支持 Range
//! `<video>` 拖进度条时，浏览器会送 `Range: bytes=123456789-`，意思是「从这个位置开始给我」。
//! 服务端要回 `206 Partial Content` 和 `Content-Range: bytes 起-止/总长`。
//! 如果不支持、每次都回整个文件，浏览器就不知道怎么跳 —— 进度条拖不动，而且一个 4 GB 的视频
//! 会被整个读进内存。所以这里每次最多只回 [`RANGE_CHUNK`] 这么多，浏览器不够会自己再要。

use std::borrow::Cow;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;

use percent_encoding::percent_decode_str;
use tauri::http::{header, Request, Response, StatusCode};
use tauri::{AppHandle, Manager};

use crate::error::{msg, AppResult};
use crate::media;
use crate::pages::MangaSource;
use crate::state::AppState;
use crate::volume;

/// 每次 Range 回应最多给多少字节。太小会请求太多次，太大拖进度条时要等比较久
const RANGE_CHUNK: u64 = 4 * 1024 * 1024;

type Resp = Response<Cow<'static, [u8]>>;

/// 在背景线程里被调用（见 lib.rs）：读文件可能要几十毫秒，不能卡住界面
pub fn handle(app: &AppHandle, request: &Request<Vec<u8>>) -> Resp {
    let segments: Vec<String> = request
        .uri()
        .path()
        .split('/')
        .filter(|s| !s.is_empty())
        .map(|s| percent_decode_str(s).decode_utf8_lossy().into_owned())
        .collect();
    let parts: Vec<&str> = segments.iter().map(String::as_str).collect();
    let state = app.state::<AppState>();
    let result = match parts.as_slice() {
        ["thumb", id] => thumb(&state, id),
        ["sprite", id] => sprite(&state, id),
        ["marker", id] => marker(&state, id),
        ["item", id, "page", n] => page(&state, id, n, false),
        ["item", id, "pagethumb", n] => page(&state, id, n, true),
        ["item", id, "video"] => {
            let range = request.headers().get(header::RANGE).and_then(|v| v.to_str().ok());
            video(&state, id, range)
        }
        _ => Err(msg("网址格式不对")),
    };
    result.unwrap_or_else(|e| text(StatusCode::NOT_FOUND, &e.to_string()))
}

/// 组回应失败时（只有 header 写错才会）的备用：空的 200
fn empty() -> Resp {
    Response::new(Cow::Owned(Vec::new()))
}

fn text(status: StatusCode, message: &str) -> Resp {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
        .body(Cow::Owned(message.as_bytes().to_vec()))
        .unwrap_or_else(|_| empty())
}

fn bytes(content_type: &str, body: Vec<u8>, cache: &str) -> Resp {
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, content_type)
        .header(header::CACHE_CONTROL, cache)
        .body(Cow::Owned(body))
        .unwrap_or_else(|_| empty())
}

fn parse_id(id: &str) -> AppResult<i64> {
    id.parse().map_err(|_| msg("id 不是数字"))
}

/// 作品现在的完整路径：(格式, 路径, 指纹)。
/// 硬盘没接上、或扫描时发现文件不见了，回传一句说明（会显示在界面上）
pub fn item_path(state: &AppState, id: i64) -> AppResult<(String, PathBuf, String)> {
    let conn = state.conn()?;
    let (format, volume_id, rel, fingerprint, label, missing): (String, i64, String, String, String, bool) = conn
        .query_row(
            "SELECT i.format, i.volume_id, i.rel_path, i.fingerprint, v.label, i.missing_since IS NOT NULL
             FROM item i JOIN volume v ON v.id = i.volume_id WHERE i.id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
        )
        .map_err(|_| msg("找不到这个作品"))?;
    if missing {
        return Err(msg(format!("上次扫描时在「{label}」上找不到这个文件（搬走或删掉了），重新扫描它所在的目录就会认回来")));
    }
    let root = state.mounts().get(&volume_id).cloned().ok_or_else(|| msg(format!("请接上「{label}」")))?;
    Ok((format, volume::join(&root, &rel), fingerprint))
}

fn thumb(state: &AppState, id: &str) -> AppResult<Resp> {
    let conn = state.conn()?;
    let fingerprint: String = conn
        .query_row("SELECT fingerprint FROM item WHERE id = ?1", [parse_id(id)?], |r| r.get(0))
        .map_err(|_| msg("找不到这个作品"))?;
    let body = std::fs::read(media::thumb_path(&state.paths.thumbs_dir, &fingerprint))?;
    // 缩略图按指纹命名，内容不会变，可以让 WebView 缓存
    Ok(bytes("image/jpeg", body, "max-age=86400"))
}

/// 漫画第 n 页（从 1 开始）；`thumb` = 要小缩略图
fn page(state: &AppState, id: &str, n: &str, thumb: bool) -> AppResult<Resp> {
    let id = parse_id(id)?;
    let n: usize = n.parse().map_err(|_| msg("页码不是数字"))?;
    if n == 0 {
        return Err(msg("页码从 1 开始"));
    }
    let (format, path, fingerprint) = item_path(state, id)?;
    // 小缩略图已经做过就直接给，连硬盘都不用碰（硬盘没接上时上面 item_path 就会先报错）
    let thumb_file = media::page_thumb_path(&state.paths.thumbs_dir, &fingerprint, n);
    if thumb && thumb_file.is_file() {
        return Ok(bytes("image/jpeg", std::fs::read(&thumb_file)?, "max-age=86400"));
    }
    let source = MangaSource::new(path, &format);
    let names = state.page_names(id, &fingerprint, || source.list_pages())?;
    let name = names.get(n - 1).ok_or_else(|| msg(format!("没有第 {n} 页")))?;
    let (body, mime) = source.read_named(name)?;
    if !thumb {
        return Ok(bytes(mime, body, "max-age=3600"));
    }
    media::make_image_thumb(&body, &thumb_file, media::PAGE_THUMB_W)?;
    Ok(bytes("image/jpeg", std::fs::read(&thumb_file)?, "max-age=86400"))
}

/// 悬停预览：做过就直接给（硬盘没接也行）；没做过就当场做（要几秒，只有第一次）
fn sprite(state: &AppState, id: &str) -> AppResult<Resp> {
    let id = parse_id(id)?;
    let (fingerprint, duration): (String, Option<f64>) = state
        .conn()?
        .query_row(
            "SELECT i.fingerprint, v.duration_s FROM item i JOIN item_video v ON v.item_id = i.id WHERE i.id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|_| msg("找不到这个视频"))?;
    let out = media::sprite_path(&state.paths.thumbs_dir, &fingerprint);
    if !out.is_file() {
        let ffmpeg = state.tools.ffmpeg.as_ref().ok_or_else(|| msg("找不到 ffmpeg"))?;
        let duration = duration.ok_or_else(|| msg("不知道视频多长"))?;
        let (_, path, _) = item_path(state, id)?;
        media::make_sprite(ffmpeg, &path, duration, &out)?;
    }
    Ok(bytes("image/jpeg", std::fs::read(&out)?, "max-age=86400"))
}

fn marker(state: &AppState, id: &str) -> AppResult<Resp> {
    let body = std::fs::read(media::marker_thumb_path(&state.paths.thumbs_dir, parse_id(id)?))?;
    // 标记改了时间会重新截图，同一个网址内容会变，所以不让 WebView 长期缓存
    Ok(bytes("image/jpeg", body, "no-cache"))
}

fn video_mime(format: &str) -> &'static str {
    match format {
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "mkv" => "video/x-matroska",
        _ => "application/octet-stream",
    }
}

/// 解析 `Range: bytes=起-止`。三种写法：`bytes=100-200`、`bytes=100-`（到结尾）、`bytes=-500`（最后 500 字节）。
/// 回传 (起, 止)，都包含在内。没有 Range 就当成从头开始。
fn parse_range(header: Option<&str>, len: u64) -> Option<(u64, u64)> {
    let Some(spec) = header.and_then(|h| h.trim().strip_prefix("bytes=")) else {
        return Some((0, len.saturating_sub(1)));
    };
    // 一次要好几段（bytes=0-10,20-30）的很少见，只处理第一段
    let first = spec.split(',').next()?.trim();
    let (start, end) = first.split_once('-')?;
    let (start, end) = match (start.trim(), end.trim()) {
        ("", suffix) => {
            let n: u64 = suffix.parse().ok()?;
            (len.saturating_sub(n), len.saturating_sub(1))
        }
        (s, "") => (s.parse().ok()?, len.saturating_sub(1)),
        (s, e) => (s.parse().ok()?, e.parse::<u64>().ok()?.min(len.saturating_sub(1))),
    };
    (start <= end && start < len).then_some((start, end))
}

fn video(state: &AppState, id: &str, range: Option<&str>) -> AppResult<Resp> {
    let (format, path, _) = item_path(state, parse_id(id)?)?;
    let mut file = File::open(&path).map_err(|_| msg("打不开文件：可能刚被搬走，重新扫描一次"))?;
    let len = file.metadata()?.len();
    let Some((start, end)) = parse_range(range, len) else {
        // 416：要的范围超出文件
        return Ok(Response::builder()
            .status(StatusCode::RANGE_NOT_SATISFIABLE)
            .header(header::CONTENT_RANGE, format!("bytes */{len}"))
            .body(Cow::Owned(Vec::new()))
            .unwrap_or_else(|_| empty()));
    };
    // 一次最多给 RANGE_CHUNK，浏览器会接着要下一段
    let end = end.min(start + RANGE_CHUNK - 1);
    let mut body = vec![0u8; (end - start + 1) as usize];
    file.seek(SeekFrom::Start(start))?;
    file.read_exact(&mut body)?;
    Ok(Response::builder()
        .status(StatusCode::PARTIAL_CONTENT)
        .header(header::CONTENT_TYPE, video_mime(&format))
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{len}"))
        .header(header::CONTENT_LENGTH, body.len().to_string())
        .body(Cow::Owned(body))
        .unwrap_or_else(|_| empty()))
}

#[cfg(test)]
mod tests {
    use super::parse_range;

    #[test]
    fn ranges() {
        assert_eq!(parse_range(None, 1000), Some((0, 999)));
        assert_eq!(parse_range(Some("bytes=0-"), 1000), Some((0, 999)));
        assert_eq!(parse_range(Some("bytes=100-199"), 1000), Some((100, 199)));
        assert_eq!(parse_range(Some("bytes=900-5000"), 1000), Some((900, 999)));
        assert_eq!(parse_range(Some("bytes=-100"), 1000), Some((900, 999)));
        assert_eq!(parse_range(Some("bytes=1000-"), 1000), None);
        assert_eq!(parse_range(Some("bytes=abc"), 1000), None);
    }
}
