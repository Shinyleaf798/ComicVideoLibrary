//! 找外部程序：ffmpeg、ffprobe（扫描视频用）、mpv（外部播放器）。
//!
//! 找的顺序：
//! 1. 软件自己的 exe 旁边 —— 以后打包时 ffmpeg / ffprobe 会作为 sidecar 放在这里
//! 2. 开发机上装好的位置 `G:\Programming\ffmpeg\*\bin\`、`G:\Programming\mpv\`
//!    （M7 的设置页会让用户自己指定，到时这一段改成读设置）
//! 3. 系统 PATH
//!
//! 找不到也不算错：扫描照样进行，只是视频没有时长和缩略图。

use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Default)]
pub struct Tools {
    pub ffmpeg: Option<PathBuf>,
    pub ffprobe: Option<PathBuf>,
    pub mpv: Option<PathBuf>,
}

impl Tools {
    pub fn find() -> Self {
        let ffmpeg_dirs = dev_ffmpeg_bins();
        let mpv_dirs = vec![PathBuf::from(r"G:\Programming\mpv")];
        Self {
            ffmpeg: find_exe("ffmpeg", &ffmpeg_dirs),
            ffprobe: find_exe("ffprobe", &ffmpeg_dirs),
            mpv: find_exe("mpv", &mpv_dirs),
        }
    }
}

/// `G:\Programming\ffmpeg` 底下每个版本文件夹的 `bin`（版本号会变，所以不写死）
fn dev_ffmpeg_bins() -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(r"G:\Programming\ffmpeg") else { return Vec::new() };
    entries.flatten().map(|e| e.path().join("bin")).filter(|p| p.is_dir()).collect()
}

fn find_exe(name: &str, extra_dirs: &[PathBuf]) -> Option<PathBuf> {
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let beside_exe = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf));
    let path_dirs = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect::<Vec<_>>()).unwrap_or_default();
    beside_exe
        .into_iter()
        .chain(extra_dirs.iter().cloned())
        .chain(path_dirs)
        .map(|dir| dir.join(&file))
        .find(|p| p.is_file())
}

/// 建一个不会弹出黑色命令行窗口的子进程（ffmpeg / ffprobe 是命令行程序）
pub fn quiet_command(program: &Path) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}
