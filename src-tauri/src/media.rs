//! 视频信息和缩略图：调用 ffprobe / ffmpeg（外部程序，见 tools.rs）。
//! 漫画封面缩略图用 `image` crate 自己做，不需要 ffmpeg。

use std::path::{Path, PathBuf};

use image::codecs::jpeg::JpegEncoder;

use crate::error::{msg, AppResult};
use crate::tools::quiet_command;

/// 缩略图宽度（像素）。网格最大约 240px 宽，留一点给高 DPI 屏幕
pub const MANGA_THUMB_W: u32 = 360;
/// 详情页「全部页面」的小缩略图（网格约 120px 宽）
pub const PAGE_THUMB_W: u32 = 240;
const VIDEO_THUMB_W: u32 = 480;

/// 缩略图按指纹命名：作品搬家、改名后，缩略图照样对得上
pub fn thumb_path(thumbs_dir: &Path, fingerprint: &str) -> PathBuf {
    thumbs_dir.join(format!("{fingerprint}.jpg"))
}

/// 用漫画第一页做封面缩略图
pub fn make_manga_thumb(page_bytes: &[u8], out: &Path) -> AppResult<()> {
    make_image_thumb(page_bytes, out, MANGA_THUMB_W)
}

/// 某一页的小缩略图放哪里：`thumbs/pages/<指纹>/<页码>.jpg`（按需生成，删掉也没关系）
pub fn page_thumb_path(thumbs_dir: &Path, fingerprint: &str, page: usize) -> PathBuf {
    thumbs_dir.join("pages").join(fingerprint).join(format!("{page}.jpg"))
}

/// 把一张图缩成宽 `width` 的 JPEG
pub fn make_image_thumb(page_bytes: &[u8], out: &Path, width: u32) -> AppResult<()> {
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let img = image::load_from_memory(page_bytes)?;
    // thumbnail 会保持比例，缩到「宽不超过 W、高不超过 1.5W」之内
    // （条漫的长图会被高度限制住，变得很窄，所以高度放宽到 4 倍）
    let small = img.thumbnail(width, width * 4);
    // JPEG 没有透明通道，PNG / WebP 先转成 RGB
    let rgb = image::DynamicImage::ImageRgb8(small.to_rgb8());
    let file = std::io::BufWriter::new(std::fs::File::create(out)?);
    rgb.write_with_encoder(JpegEncoder::new_with_quality(file, 82))?;
    Ok(())
}

#[derive(Debug, Default, Clone)]
pub struct VideoProbe {
    pub duration_s: Option<f64>,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub codec: Option<String>,
}

/// ffprobe 读时长、分辨率、编码（只看第一条视频流）
pub fn probe_video(ffprobe: &Path, file: &Path) -> AppResult<VideoProbe> {
    let output = quiet_command(ffprobe)
        .args(["-v", "error", "-select_streams", "v:0"])
        .args(["-show_entries", "stream=codec_name,width,height:format=duration"])
        .args(["-of", "json"])
        .arg(file)
        .output()?;
    if !output.status.success() {
        return Err(msg(format!("ffprobe 读不了这个文件：{}", String::from_utf8_lossy(&output.stderr).trim())));
    }
    let json: serde_json::Value =
        serde_json::from_slice(&output.stdout).map_err(|e| msg(format!("ffprobe 输出看不懂：{e}")))?;
    let stream = &json["streams"][0];
    Ok(VideoProbe {
        // ffprobe 的时长是字符串，例如 "1234.567000"
        duration_s: json["format"]["duration"].as_str().and_then(|s| s.parse().ok()),
        width: stream["width"].as_i64(),
        height: stream["height"].as_i64(),
        codec: stream["codec_name"].as_str().map(str::to_owned),
    })
}

/// ffmpeg 在 `at_s` 秒截一帧，存成 JPEG
pub fn grab_frame(ffmpeg: &Path, file: &Path, at_s: f64, out: &Path) -> AppResult<()> {
    let status = quiet_command(ffmpeg)
        // -ss 放在 -i 前面 = 先跳到附近的关键帧再解码，长视频也很快
        .args(["-v", "error", "-y", "-ss", &format!("{at_s:.2}"), "-i"])
        .arg(file)
        .args(["-frames:v", "1", "-vf", &format!("scale={VIDEO_THUMB_W}:-2"), "-q:v", "4"])
        .arg(out)
        .status()?;
    if status.success() && out.is_file() {
        Ok(())
    } else {
        Err(msg("ffmpeg 截图失败"))
    }
}

// ---------------------------------------------------------------- 悬停预览（雪碧图）

/// 悬停预览截几帧
pub const SPRITE_FRAMES: u32 = 12;
/// 每一帧的大小（16:9；直的视频会在左右补黑边）
pub const SPRITE_TILE_W: u32 = 320;
pub const SPRITE_TILE_H: u32 = 180;

/// 雪碧图放哪里：`thumbs/sprites/<指纹>.jpg`
pub fn sprite_path(thumbs_dir: &Path, fingerprint: &str) -> PathBuf {
    thumbs_dir.join("sprites").join(format!("{fingerprint}.jpg"))
}

/// 时间标记的截图：`thumbs/markers/<标记 id>.jpg`
pub fn marker_thumb_path(thumbs_dir: &Path, marker_id: i64) -> PathBuf {
    thumbs_dir.join("markers").join(format!("{marker_id}.jpg"))
}

/// ffmpeg 在 `at_s` 秒截一帧，缩成 W×H（补黑边），直接从 stdout 拿回 JPEG（不经过暂存文件）
fn grab_tile(ffmpeg: &Path, file: &Path, at_s: f64) -> AppResult<image::DynamicImage> {
    let filter = format!(
        "scale={SPRITE_TILE_W}:{SPRITE_TILE_H}:force_original_aspect_ratio=decrease,pad={SPRITE_TILE_W}:{SPRITE_TILE_H}:(ow-iw)/2:(oh-ih)/2"
    );
    let output = quiet_command(ffmpeg)
        .args(["-v", "error", "-ss", &format!("{at_s:.2}"), "-i"])
        .arg(file)
        .args(["-frames:v", "1", "-vf", &filter, "-f", "image2pipe", "-vcodec", "mjpeg", "-q:v", "5", "-"])
        .output()?;
    if !output.status.success() || output.stdout.is_empty() {
        return Err(msg("ffmpeg 截图失败"));
    }
    Ok(image::load_from_memory(&output.stdout)?)
}

/// 做悬停预览用的雪碧图：在 1/24、3/24、5/24……的位置各截一帧，横着拼成一长条（12 × 320 = 3840 宽）。
///
/// 为什么不用 ffmpeg 的 `fps` + `tile` 一次做完：那样要把整个视频从头解码到尾，
/// 在 HDD 上一部长片要好几分钟。分 12 次「先跳到位置再截」，每次只解码一点点。
/// 某一帧截失败就留黑的，不影响其他帧。先写到暂存文件再改名，别人不会读到写一半的图。
pub fn make_sprite(ffmpeg: &Path, file: &Path, duration_s: f64, out: &Path) -> AppResult<()> {
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut sheet = image::RgbImage::new(SPRITE_TILE_W * SPRITE_FRAMES, SPRITE_TILE_H);
    let mut ok = 0;
    for i in 0..SPRITE_FRAMES {
        let at = duration_s * (i as f64 + 0.5) / SPRITE_FRAMES as f64;
        if let Ok(tile) = grab_tile(ffmpeg, file, at) {
            image::imageops::replace(&mut sheet, &tile.to_rgb8(), (i * SPRITE_TILE_W) as i64, 0);
            ok += 1;
        }
    }
    if ok == 0 {
        return Err(msg("一帧都截不出来"));
    }
    let tmp = out.with_extension("tmp");
    {
        let file = std::io::BufWriter::new(std::fs::File::create(&tmp)?);
        image::DynamicImage::ImageRgb8(sheet).write_with_encoder(JpegEncoder::new_with_quality(file, 75))?;
    }
    std::fs::rename(&tmp, out)?;
    Ok(())
}

/// 时间标记的截图（和视频缩略图一样大）
pub fn make_marker_thumb(ffmpeg: &Path, file: &Path, at_s: f64, out: &Path) -> AppResult<()> {
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir)?;
    }
    grab_frame(ffmpeg, file, at_s, out)
}

/// WebView2（Chromium）内置播放器能不能直接放。
/// HEVC 要看电脑有没有装 HEVC 扩展和硬件解码，不保险，先当成放不了（会提示用 mpv）。
pub fn playable_inline(format: &str, codec: Option<&str>) -> bool {
    let container_ok = matches!(format, "mp4" | "m4v" | "webm" | "mov");
    let codec_ok = matches!(codec, Some("h264" | "vp8" | "vp9" | "av1") | None);
    container_ok && codec_ok
}
