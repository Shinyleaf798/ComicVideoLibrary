//! 软件的共用状态：资料目录在哪、外部程序在哪、哪些硬盘接着、现在有没有在扫描。
//! 指令通过 `State<AppState>` 拿到它，不用全局变量。

use std::collections::HashMap;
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
    /// 最近打开的几部漫画的页面列表（见 [`AppState::page_names`]）
    page_cache: Mutex<HashMap<i64, PageList>>,
    /// 正在跑的批量抓取（一次只跑一批）；里面是取消旗标
    pub fetch_job: Mutex<Option<Arc<AtomicBool>>>,
}

/// 一部漫画排好序的页面名称。记着指纹：文件换了（重新扫描后指纹变了）就重新列
#[derive(Clone)]
pub struct PageList {
    pub fingerprint: String,
    pub names: Arc<Vec<String>>,
}

/// 页面列表最多记几部（每部只是一串文件名，很小）
const PAGE_CACHE_MAX: usize = 32;

/// 锁住时如果另一个线程拿着锁 panic 了，锁会被标成「中毒」；里面的资料照样能用，不让软件卡死
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl AppState {
    pub fn open(paths: AppPaths) -> AppResult<Self> {
        std::fs::create_dir_all(&paths.thumbs_dir)?;
        let mut conn = db::open(&paths.db_file)?;
        db::migrate(&mut conn)?;
        crate::catalog::backfill_name_norm(&conn)?;
        crate::catalog::split_mixed_scopes(&conn)?;
        let mounts = library::refresh_mounts(&conn)?;
        Ok(Self {
            paths,
            tools: Tools::find(),
            scan: Mutex::new(None),
            mounts: Mutex::new(mounts),
            page_cache: Mutex::new(HashMap::new()),
            fetch_job: Mutex::new(None),
        })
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

    /// 一部漫画的页面列表。翻页时每一页都要用，但列一次文件夹 / 读一次压缩包目录
    /// 在 HDD 上要几十毫秒，所以记起来；`list` 只在没记过（或文件换了）时才调用。
    pub fn page_names(
        &self,
        id: i64,
        fingerprint: &str,
        list: impl FnOnce() -> AppResult<Vec<String>>,
    ) -> AppResult<Arc<Vec<String>>> {
        if let Some(hit) = lock(&self.page_cache).get(&id).filter(|p| p.fingerprint == fingerprint) {
            return Ok(Arc::clone(&hit.names));
        }
        // 列的时候不拿着锁：别的请求照样可以读缓存
        let names = Arc::new(list()?);
        let mut cache = lock(&self.page_cache);
        if cache.len() >= PAGE_CACHE_MAX {
            cache.clear(); // 简单粗暴：满了就全部清掉，重新开始记
        }
        cache.insert(id, PageList { fingerprint: fingerprint.to_owned(), names: Arc::clone(&names) });
        Ok(names)
    }
}
