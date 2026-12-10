//! 软件的共用状态：资料目录在哪、外部程序在哪、现在有没有在扫描。
//! 指令通过 `State<AppState>` 拿到它，不用全局变量。

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard};

use rusqlite::Connection;

use crate::db;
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
}

impl AppState {
    pub fn open(paths: AppPaths) -> AppResult<Self> {
        std::fs::create_dir_all(&paths.thumbs_dir)?;
        let mut conn = db::open(&paths.db_file)?;
        db::migrate(&mut conn)?;
        Ok(Self { paths, tools: Tools::find(), scan: Mutex::new(None) })
    }

    /// 开一个新的数据库连接（为什么每次开新的，见 db.rs 开头）
    pub fn conn(&self) -> AppResult<Connection> {
        Ok(db::open(&self.paths.db_file)?)
    }

    pub fn scan_slot(&self) -> MutexGuard<'_, Option<ScanJob>> {
        // 别的线程拿着锁时 panic，锁会被标成「中毒」；里面只是一个 Option，照样能用
        self.scan.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}
