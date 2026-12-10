//! 认硬盘（Volume）：作品记在「哪块硬盘 + 相对路径」底下，而不是绝对路径。
//!
//! 为什么不直接记 `E:\Seed\…`：外接 HDD 每次插上分到的盘符不一定一样（今天 E:，明天 F:），
//! NAS 也可能一下用 `Z:`、一下用 `\\nas\share`。所以要找一个**跟着硬盘走**的身份：
//!
//! | 情况 | key | 例子 |
//! | --- | --- | --- |
//! | 本机硬盘、外接 HDD、U 盘 | `serial:<文件系统>-<卷序号>` | `serial:NTFS-1A2B3C4D` |
//! | NAS（UNC 路径或映射的网络磁盘） | `unc:<共享根目录，小写>` | `unc:\\nas\media\` |
//!
//! 卷序号是格式化时写进硬盘的，换盘符不会变（重新格式化才会变）。
//! NAS 不用卷序号：同一台 NAS 上两个共享可能在同一个磁盘上、序号一样，会认错。

use std::path::{Path, PathBuf};

/// 认出来的一个硬盘
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VolumeInfo {
    /// 跟着硬盘走的身份（见模块说明）
    pub key: String,
    /// 卷标（磁盘属性里的名字）；没有卷标就用盘符或共享名
    pub label: String,
    /// 现在的根目录：`E:\`、`\\nas\media\`
    pub root: PathBuf,
}

/// 把一个路径拆成「它在哪块硬盘」和「相对那块硬盘根目录的路径（用 / 分隔）」
pub fn locate(path: &Path) -> Option<(VolumeInfo, String)> {
    let info = identify(path)?;
    let rel = path
        .strip_prefix(&info.root)
        .ok()?
        .components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/");
    Some((info, rel))
}

/// 相对路径（/ 分隔）接回某个根目录底下
pub fn join(root: &Path, rel: &str) -> PathBuf {
    let mut path = root.to_path_buf();
    path.extend(rel.split('/').filter(|s| !s.is_empty()));
    path
}

#[cfg(windows)]
mod imp {
    use super::VolumeInfo;
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::path::{Path, PathBuf};

    use windows_sys::Win32::NetworkManagement::WNet::WNetGetConnectionW;
    use windows_sys::Win32::Storage::FileSystem::{
        GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW, GetVolumePathNameW,
    };
    use windows_sys::Win32::System::Diagnostics::Debug::{SetErrorMode, SEM_FAILCRITICALERRORS, SEM_NOOPENFILEERRORBOX};

    /// GetDriveTypeW 的回传值：网络磁盘
    const DRIVE_REMOTE: u32 = 4;

    /// 空的读卡器、光驱被问到时，Windows 会弹「请插入磁盘」的对话框。启动时关掉一次就好
    pub fn quiet_errors() {
        unsafe {
            SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX);
        }
    }

    /// Rust 字符串 → Windows API 要的 UTF-16（结尾补 0）
    fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
        s.encode_wide().chain(std::iter::once(0)).collect()
    }

    /// UTF-16 缓冲区（到第一个 0 为止）→ Rust 字符串
    fn from_wide(buf: &[u16]) -> String {
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        OsString::from_wide(&buf[..end]).to_string_lossy().into_owned()
    }

    /// 一个路径所在的卷根目录（会处理挂载点和 UNC）：`E:\Seed\x` → `E:\`
    fn volume_root(path: &Path) -> Option<PathBuf> {
        let mut buf = [0u16; 1024];
        let ok = unsafe { GetVolumePathNameW(wide(path.as_os_str()).as_ptr(), buf.as_mut_ptr(), buf.len() as u32) };
        (ok != 0).then(|| PathBuf::from(from_wide(&buf)))
    }

    /// 映射的网络磁盘（`Z:`）实际连到哪个共享：`\\nas\media`
    fn mapped_share(letter: &str) -> Option<String> {
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let local = wide(std::ffi::OsStr::new(letter));
        let err = unsafe { WNetGetConnectionW(local.as_ptr(), buf.as_mut_ptr(), &mut len) };
        (err == 0).then(|| from_wide(&buf))
    }

    pub fn identify(path: &Path) -> Option<VolumeInfo> {
        let root = volume_root(path)?;
        let root_text = root.to_string_lossy().into_owned();
        let root_w = wide(root.as_os_str());

        // NAS：UNC 根目录，或盘符其实是映射的网络磁盘
        let share = if root_text.starts_with(r"\\") {
            Some(root_text.clone())
        } else if unsafe { GetDriveTypeW(root_w.as_ptr()) } == DRIVE_REMOTE {
            mapped_share(root_text.trim_end_matches('\\')).map(|s| format!("{}\\", s.trim_end_matches('\\')))
        } else {
            None
        };
        if let Some(share) = share {
            let label = share.trim_end_matches('\\').rsplit('\\').next().unwrap_or(&share).to_owned();
            return Some(VolumeInfo { key: format!("unc:{}", share.to_lowercase()), label, root });
        }

        // 本机 / 外接硬盘：卷序号
        let mut name = [0u16; 261];
        let mut fs = [0u16; 261];
        let mut serial = 0u32;
        let ok = unsafe {
            GetVolumeInformationW(
                root_w.as_ptr(),
                name.as_mut_ptr(),
                name.len() as u32,
                &mut serial,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                fs.as_mut_ptr(),
                fs.len() as u32,
            )
        };
        if ok == 0 {
            return None; // 空的读卡器、没放光盘的光驱
        }
        let label = match from_wide(&name) {
            n if n.trim().is_empty() => root_text.trim_end_matches('\\').to_owned(), // 没卷标就叫「E:」
            n => n,
        };
        Some(VolumeInfo { key: format!("serial:{}-{serial:08X}", from_wide(&fs)), label, root })
    }

    /// 现在接着的所有盘符（A: ~ Z:）
    pub fn mounted() -> Vec<VolumeInfo> {
        let mask = unsafe { GetLogicalDrives() };
        (0..26u8)
            .filter(|i| mask & (1 << i) != 0)
            .filter_map(|i| identify(Path::new(&format!("{}:\\", (b'A' + i) as char))))
            .collect()
    }
}

/// 非 Windows（目前用不到，只是让代码编译得过）：用路径本身当身份
#[cfg(not(windows))]
mod imp {
    use super::VolumeInfo;
    use std::path::Path;

    pub fn quiet_errors() {}

    pub fn identify(path: &Path) -> Option<VolumeInfo> {
        let root = path.ancestors().last()?.to_path_buf();
        Some(VolumeInfo { key: format!("path:{}", root.display()), label: root.display().to_string(), root })
    }

    pub fn mounted() -> Vec<VolumeInfo> {
        identify(Path::new("/")).into_iter().collect()
    }
}

pub use imp::{identify, mounted, quiet_errors};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifies_temp_dir() {
        let dir = std::env::temp_dir();
        let (info, rel) = locate(&dir).expect("认得出暂存目录所在的硬盘");
        assert!(info.key.starts_with("serial:") || info.key.starts_with("unc:"), "{}", info.key);
        assert_eq!(join(&info.root, &rel), dir.components().collect::<PathBuf>());
        // 同一块硬盘，从哪个路径问都是同一个 key
        assert_eq!(identify(&info.root).unwrap().key, info.key);
        assert!(mounted().iter().any(|v| v.key == info.key));
    }
}
