//! 用真实视频测 ffmpeg 相关的功能（雪碧图、标记截图）。
//! 需要本机有 ffmpeg 和 E:\Seed\Bengugu 的视频；没有就直接跳过（不算失败）。

use std::path::PathBuf;

use mylibrary_lib::media;
use mylibrary_lib::tools::Tools;

fn sample_video() -> Option<PathBuf> {
    std::fs::read_dir(r"E:\Seed\Bengugu").ok()?.flatten().map(|e| e.path()).find(|p| {
        p.extension().is_some_and(|e| e.eq_ignore_ascii_case("mp4"))
    })
}

#[test]
fn sprite_has_twelve_tiles() {
    let (Some(video), Tools { ffmpeg: Some(ffmpeg), ffprobe: Some(ffprobe), .. }) = (sample_video(), Tools::find()) else {
        eprintln!("没有 ffmpeg 或样本视频，跳过");
        return;
    };
    let probe = media::probe_video(&ffprobe, &video).unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path().join("sprites").join("x.jpg");
    let started = std::time::Instant::now();
    media::make_sprite(&ffmpeg, &video, probe.duration_s.unwrap(), &out).unwrap();
    eprintln!("雪碧图用了 {:.1} 秒", started.elapsed().as_secs_f64());
    let img = image::open(&out).unwrap();
    assert_eq!((img.width(), img.height()), (media::SPRITE_TILE_W * media::SPRITE_FRAMES, media::SPRITE_TILE_H));
    assert!(!out.with_extension("tmp").exists(), "暂存文件要改名掉");

    let marker = tmp.path().join("markers").join("1.jpg");
    media::make_marker_thumb(&ffmpeg, &video, 5.0, &marker).unwrap();
    assert!(marker.is_file());
}
