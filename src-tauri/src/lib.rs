//! 漫画视频库的 Rust 后端。
//!
//! 模块一览：
//! - `commands`    前端能调用的指令
//! - `protocol`    `media://` 协议：缩略图、漫画页面、视频（支持 Range）
//! - `scan`        扫描目录（线程池 + channel）
//! - `db`          SQLite 连接和建表
//! - `volume`      认硬盘（卷序号 / NAS 共享），不靠盘符
//! - `library`     硬盘和媒体库目录的数据库操作、哪些硬盘接着
//! - `fingerprint` 文件 / 文件夹指纹
//! - `pages`       漫画页面（文件夹或压缩包）
//! - `media`       ffprobe / ffmpeg、缩略图
//! - `tools`       找外部程序
//! - `state`       共用状态

use tauri::webview::Color;
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

mod commands;
mod protocol;
// 下面这些是 pub：examples/ 和以后的 tests/ 要直接用（不经过 Tauri）
pub mod db;
pub mod batch;
pub mod catalog;
pub mod collections;
pub mod error;
pub mod fetch;
pub mod filter;
pub mod fingerprint;
pub mod folder_tags;
pub mod library;
pub mod media;
pub mod names;
pub mod pages;
pub mod scan;
pub mod search;
pub mod sources;
pub mod state;
pub mod tools;
pub mod volume;

use state::{AppPaths, AppState};

/// 主窗口的 label，`capabilities/default.json` 用它认窗口
const MAIN_WINDOW: &str = "main";

pub fn run() {
    tauri::Builder::default()
        // 只允许开一个实例，避免两个窗口同时写同一个数据库。一定要第一个注册
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        // 每个请求开一个线程处理：视频一段 4 MB、从 HDD 读可能要几十毫秒，不能占着主线程
        .register_asynchronous_uri_scheme_protocol("media", |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            std::thread::spawn(move || responder.respond(protocol::handle(&app, &request)));
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_library_dirs,
            commands::pick_folder,
            commands::add_library_dir,
            commands::rescan_library_dir,
            commands::cancel_scan,
            commands::list_items,
            commands::get_item,
            commands::mark_opened,
            commands::open_external,
            commands::continue_items,
            commands::random_items,
            commands::save_read_progress,
            commands::set_manga_direction,
            commands::set_rating,
            commands::show_in_folder,
            commands::get_settings,
            commands::set_setting,
            commands::get_app_info,
            commands::save_watch_progress,
            commands::related_items,
            commands::list_markers,
            commands::add_marker,
            commands::update_marker,
            commands::delete_marker,
            commands::list_entities,
            commands::item_entities,
            commands::suggest_entities,
            commands::create_entity,
            commands::save_entity_names,
            commands::link_entity,
            commands::merge_entities,
            commands::delete_entity,
            commands::item_titles,
            commands::save_item_titles,
            commands::regen_romaji,
            commands::search,
            commands::import_folder_tags,
            commands::get_entities,
            commands::filter_items,
            commands::list_collections,
            commands::create_collection,
            commands::create_smart_collection,
            commands::update_smart_collection,
            commands::rename_collection,
            commands::delete_collection,
            commands::reorder_collections,
            commands::item_collections,
            commands::set_item_collection,
            commands::collection_items,
            commands::remove_from_collection,
            commands::random_collection_item,
            commands::batch_apply,
            commands::undo_batch,
            commands::pending_undo,
            commands::list_sources,
            commands::add_source,
            commands::remove_source,
            commands::fetch_proposal,
            commands::apply_fetch,
            commands::fetch_batch,
            commands::cancel_fetch_batch,
            commands::get_fetch_prefs,
            commands::open_url,
            commands::merge_suggestions,
            commands::fetch_status,
            commands::list_hidden_items,
            commands::unhide_items,
        ])
        .setup(|app| {
            volume::quiet_errors();
            let state = AppState::open(AppPaths::resolve())?;
            eprintln!("[mylibrary] 资料目录：{}", state.paths.data_dir.display());
            eprintln!("[mylibrary] 外部程序：{:?}", state.tools);
            app.manage(state);
            create_main_window(app.handle())?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("漫画视频库启动失败");
}

/// 窗口在这里建（不写在 tauri.conf.json），才能挂上「禁止导航到外部网站」
fn create_main_window(app: &tauri::AppHandle) -> tauri::Result<()> {
    WebviewWindowBuilder::new(app, MAIN_WINDOW, WebviewUrl::default())
        .title("漫画视频库")
        .inner_size(1360.0, 880.0)
        .min_inner_size(960.0, 640.0)
        // 和页面背景同色（#1f1f1f），启动时不会先闪一下白
        .background_color(Color(0x1f, 0x1f, 0x1f, 0xff))
        .on_navigation(is_app_url)
        .build()?;
    Ok(())
}

/// 软件自己的页面：打包后是 `http://tauri.localhost`，开发时是 Vite 的 `http://localhost:1420`
fn is_app_url(url: &tauri::Url) -> bool {
    match url.host_str() {
        Some("tauri.localhost") => true,
        Some("localhost") => cfg!(debug_assertions) && url.port() == Some(1420),
        _ => false,
    }
}
