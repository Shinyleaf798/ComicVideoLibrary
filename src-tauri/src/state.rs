//! 软件的共用状态：资料目录在哪、外部程序在哪、哪些硬盘接着、现在有没有在扫描。
//! 指令通过 `State<AppState>` 拿到它，不用全局变量。

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard};

use rusqlite::Connection;

use crate::db;
use crate::library::{self, Mounts};
use crate::error::AppResult;
use crate::tools::Tools;

/// 软件自己的资料（数据库、缩略图）放在哪里 —— 本机 SSD，不在 HDD / NAS 上，
/// 这样硬盘没接也能浏览（交接说明的第 1 条架构原则）。
#[derive(Debug, Clone)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub db_file: PathBuf,
    pub thumbs_dir: PathBuf,
}

impl AppPaths {
    /// - 开发版：项目里的 `.dev-data/`（看得到、好清理，也不会和正式版的资料混在一起）
    /// - 正式版：`%APPDATA%\MyLibrary`
    pub fn resolve() -> Self {
        let data_dir = if cfg!(debug_assertions) {
            Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap_or(Path::new(".")).join(".dev-data")
        } else {
            std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("MyLibrary")
        };
        Self {
            db_file: data_dir.join("library.db"),
            thumbs_dir: data_dir.join("thumbs"),
            data_dir,
        }
    }
}

/// 正在跑的扫描。一次只扫一个目录：HDD 同时读两个地方会互相拖慢
pub struct ScanJob {
    pub dir_id: i64,
    pub cancel: Arc<AtomicBool>,
}

pub struct AppState {
    pub paths: AppPaths,
    pub tools: Tools,
    scan: Mutex<Option<ScanJob>>,
    /// 上次看到的「接着的硬盘」。界面每 10 秒问一次 list_library_dirs 时更新
    mounts: Mutex<Mounts>,
}

/// 锁住时如果另一个线程拿着锁 panic 了，锁会被标成「中毒」；里面的资料照样能用，不让软件卡死
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl AppState {
    pub fn open(paths: AppPaths) -> AppResult<Self> {
        std::fs::create_dir_all(&paths.thumbs_dir)?;
        let mut conn = db::open(&paths.db_file)?;
        db::migrate(&mut conn)?;
        let mounts = library::refresh_mounts(&conn)?;
        Ok(Self { paths, tools: Tools::find(), scan: Mutex::new(None), mounts: Mutex::new(mounts) })
    }

    /// 开一个新的数据库连接（为什么每次开新的，见 db.rs 开头）
    pub fn conn(&self) -> AppResult<Connection> {
        Ok(db::open(&self.paths.db_file)?)
    }

    pub fn scan_slot(&self) -> MutexGuard<'_, Option<ScanJob>> {
        lock(&self.scan)
    }

    /// 重新看一次哪些硬盘接着（要问 Windows，几毫秒；NAS 断线时可能要几秒，所以只在背景线程调用）
    pub fn refresh_mounts(&self) -> AppResult<Mounts> {
        // 先在锁外面查完，再换进去：查的时候不挡住别人读旧的
        let mounts = library::refresh_mounts(&self.conn()?)?;
        *lock(&self.mounts) = mounts.clone();
        Ok(mounts)
    }

    /// 上次看到的「接着的硬盘」（不重新问 Windows，很快）
    pub fn mounts(&self) -> Mounts {
        lock(&self.mounts).clone()
    }
}
