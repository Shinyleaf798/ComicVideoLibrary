/// 前端**只能调用这里列出来的指令**（和 ModShelf 一样的做法）。
/// 每个指令会生成一个 `allow-<指令名>` 权限，还要在 `capabilities/default.json` 里打开才真的能用。
/// 加一个指令要改三个地方：这里、`capabilities/default.json`、`lib.rs` 的 `generate_handler!`。
const COMMANDS: &[&str] = &[
    // ---- 媒体库目录与扫描 ----
    "list_library_dirs",
    "pick_folder",
    "add_library_dir",
    "rescan_library_dir",
    "cancel_scan",
    // ---- 浏览 ----
    "list_items",
    "get_item",
    // ---- 阅读 / 播放 ----
    "mark_opened",
    "open_external",
    // ---- M2：漫画首页、详情、阅读器 ----
    "continue_items",
    "random_items",
    "save_read_progress",
    "set_manga_direction",
    "set_rating",
    "show_in_folder",
    // ---- 设置 ----
    "get_settings",
    "set_setting",
    "get_app_info",
    // ---- M3：视频 ----
    "save_watch_progress",
    "related_items",
    "list_markers",
    "add_marker",
    "update_marker",
    "delete_marker",
    // ---- M4：名称、标签、搜索 ----
    "list_entities",
    "item_entities",
    "suggest_entities",
    "create_entity",
    "save_entity_names",
    "link_entity",
    "merge_entities",
    "delete_entity",
    "item_titles",
    "save_item_titles",
    "regen_romaji",
    "search",
    "import_folder_tags",
    // ---- M5：筛选、收藏夹、批量编辑 ----
    "get_entities",
    "filter_items",
    "list_collections",
    "create_collection",
    "create_smart_collection",
    "update_smart_collection",
    "rename_collection",
    "delete_collection",
    "reorder_collections",
    "item_collections",
    "set_item_collection",
    "collection_items",
    "remove_from_collection",
    "random_collection_item",
    "batch_apply",
    "undo_batch",
    "pending_undo",
    // ---- M6：来源、按编号抓取资料 ----
    "list_sources",
    "add_source",
    "remove_source",
    "fetch_proposal",
    "apply_fetch",
    "fetch_batch",
    "cancel_fetch_batch",
    "get_fetch_prefs",
    "open_url",
    "merge_suggestions",
    "fetch_status",
    "list_hidden_items",
    "unhide_items",
];

fn main() {
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)),
    )
    .expect("tauri-build 失败");
}
