/**
 * 前端调用后端的**唯一入口**（交接说明第 3 节）：组件不直接 `invoke`，都经过这里。
 * 好处：指令名称、参数形状只写在这一个地方；以后改后端，只要对照这个文件。
 *
 * 对应的 Rust 代码在 src-tauri/src/commands.rs。
 */
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type Kind = "manga" | "video";
export type SortKey = "added" | "opened" | "title";

export interface LibraryDir {
  id: number;
  /** 现在的完整路径（硬盘没接上时是上次的路径） */
  path: string;
  kind: Kind;
  volumeId: number;
  /** 硬盘的名字（卷标，例如 HDD-01） */
  volumeLabel: string;
  /** 硬盘现在有没有接上 */
  online: boolean;
  itemCount: number;
  /** 上次扫描时找不到文件的作品数 */
  missingCount: number;
  lastScanAt: number | null;
  scanning: boolean;
}

export interface ItemSummary {
  id: number;
  kind: Kind;
  title: string;
  /** folder / zip / cbz / mp4 / mkv … */
  format: string;
  hasThumb: boolean;
  /** 硬盘接着、文件也在 → 能打开 */
  online: boolean;
  /** 扫描时找不到文件（搬走或删掉了）；记录和标签还在 */
  missing: boolean;
  volumeLabel: string;
  pageCount: number | null;
  readPage: number | null;
  durationS: number | null;
  width: number | null;
  height: number | null;
  /** 视频看到第几秒 */
  watchedS: number | null;
}

/** 视频的时间标记：endS 有值 = 片段，null = 单点 */
export interface Marker {
  id: number;
  itemId: number;
  startS: number;
  endS: number | null;
  label: string;
  hasThumb: boolean;
}

export type Direction = "rtl" | "ltr";

export interface ItemDetail extends ItemSummary {
  /** 现在的完整路径（硬盘没接上时是上次的路径） */
  path: string;
  /** 显示用的位置：`SPA60 : /Seed/漫画/作品` */
  location: string;
  size: number;
  fingerprint: string;
  codec: string | null;
  playableInline: boolean | null;
  addedAt: number;
  lastOpenedAt: number | null;
  openCount: number;
  rating: number | null;
  /** 漫画阅读方向（视频是 null） */
  direction: Direction | null;
}

export interface ScanProgress {
  dirId: number;
  phase: "discover" | "process" | "done" | "cancelled" | "error";
  done: number;
  total: number;
  current: string;
  /** 新作品 */
  added: number;
  /** 同路径、内容变了 */
  updated: number;
  /** 只是搬过位置 / 改过名（认回原来那一条） */
  moved: number;
  /** 和库里另一个作品指纹一样 */
  duplicates: number;
  /** 这次没扫到、标成「不见了」 */
  missing: number;
  skipped: number;
  failed: number;
  message: string | null;
}

// ---------------------------------------------------------------- M4：名称、标签、搜索

/** 名称的语言：zh 中文、ja 日文、en 英文、ja-Latn 罗马字 */
export type Lang = "zh" | "ja" | "en" | "ja-Latn";
/** parody =「作品」（出自哪部动漫 / 游戏）；series =「系列」（同一部作品分好几集） */
export type EntityKind = "author" | "group" | "parody" | "series" | "character" | "tag" | "actor" | "language" | "category" | "site";

export interface EntityName {
  id: number;
  lang: Lang | null;
  value: string;
  /** 自动生成的罗马字（使用者没改过） */
  isAuto: boolean;
  isAlias: boolean;
}

/** 作者、系列、角色、标签、演员…… */
export interface Entity {
  id: number;
  /** 漫画和视频的标签分开（同名也是两个） */
  scope: Kind;
  kind: EntityKind;
  names: EntityName[];
  itemCount: number;
}

/** 送给后端的名称 */
export interface NameInput {
  lang: Lang | null;
  value: string;
  isAlias: boolean;
  isAuto: boolean;
}

export interface Title {
  lang: Lang;
  value: string;
  isAuto: boolean;
  /** 简短写法（后端算好的，只给显示用；存的时候不看） */
  short?: string;
}

export interface EntityHit extends Entity {
  /** 「匹配：别名」之类 */
  reason: string;
  /** 几部作品的 id（小封面） */
  coverIds: number[];
}

export interface SearchItem extends ItemSummary {
  /** 为什么会搜到：「匹配：日文名」「通过作者「某人」」「匹配：nhentai 编号 #123456」 */
  reason: string;
}

export interface FolderTagResult {
  items: number;
  entitiesCreated: number;
  linksAdded: number;
  sourcesAdded: number;
}

// ---------------------------------------------------------------- M5：筛选、收藏夹、批量编辑

/** 多条件筛选的条件（智能收藏夹存的也是这个） */
export interface FilterQuery {
  kind: Kind;
  include: number[];
  exclude: number[];
  /** all = 全部满足；kindAny = 同类任一满足（不同类之间仍需全部满足） */
  mode: "all" | "kindAny";
  minDurationS?: number | null;
  maxDurationS?: number | null;
  /** 画质：短边至少几像素 */
  minHeight?: number | null;
  hasMarkers?: boolean;
  /** 只看还没抓到资料的（没有编号、还没抓、上次失败） */
  unfetched?: boolean;
}

/** 一部作品的抓取状态 */
export interface FetchStatus {
  itemId: number;
  noId: boolean;
  fetchedAt: number | null;
  error: string | null;
}

export interface CollectionInfo {
  id: number;
  /** true = 智能收藏夹（存的是筛选条件） */
  smart: boolean;
  kind: Kind;
  name: string;
  itemCount: number;
  coverIds: number[];
  query: FilterQuery | null;
  position: number;
}

export type BatchOp =
  | { op: "addEntities"; entityIds: number[] }
  | { op: "removeEntities"; entityIds: number[] }
  | { op: "addToCollections"; collectionIds: number[] }
  | { op: "setLanguage"; entityId: number }
  | { op: "hide" };

// ---------------------------------------------------------------- M6：来源、按编号抓取

export interface SourceInfo {
  id: number;
  /** nhentai / 包子漫画 / 番号 */
  site: string;
  externalId: string;
  url: string | null;
  downloadedAt: number | null;
}

export interface ProposedTitle {
  lang: Lang;
  current: string | null;
  fetched: string;
  /** 默认勾不勾（现在是空的才勾；不一样的是冲突，不勾） */
  checked: boolean;
}

export interface ProposedEntity {
  kind: EntityKind;
  /** nhentai 的原名 */
  name: string;
  /** nhentai 的种类：artist / group / parody / character / tag */
  nhType: string;
  /** 中文名（对照表的，或「原创」） */
  zh: string | null;
  /** 库里已经有的同一个标签 */
  existing: Entity | null;
  /** 这部作品已经有了 */
  linked: boolean;
  /** 在跳过清单里 */
  skipped: boolean;
  checked: boolean;
}

export interface Proposal {
  itemId: number;
  galleryId: string;
  pages: number | null;
  titles: ProposedTitle[];
  entities: ProposedEntity[];
}

export interface ApplyEntity {
  kind: EntityKind;
  name: string;
  zh: string | null;
  /** 要连到的现有标签；null = 新建 */
  entityId: number | null;
}

export interface FetchPrefs {
  /** 两次请求之间至少隔几秒（最少 3） */
  interval: number;
  /** 抓到也不要的 tag（nhentai 英文原名） */
  skipTags: string[];
}

export interface FetchProgress {
  done: number;
  total: number;
  current: string;
  ok: number;
  failed: number;
  noId: number;
  running: boolean;
  message: string | null;
  /** 结束时才有：这一批抓到的全部 tag */
  tags: { name: string; count: number; zh: string | null; skipped: boolean }[];
}

export interface AppInfo {
  version: string;
  dataDir: string;
  dbFile: string;
  thumbsDir: string;
  /** 找不到是 null */
  ffmpeg: string | null;
  ffprobe: string | null;
  mpv: string | null;
}

export const api = {
  listLibraryDirs: () => invoke<LibraryDir[]>("list_library_dirs"),
  /** 打开选文件夹的对话框；取消时回传 null */
  pickFolder: () => invoke<string | null>("pick_folder"),
  addLibraryDir: (path: string, kind: Kind) => invoke<number>("add_library_dir", { path, kind }),
  rescanLibraryDir: (id: number) => invoke<void>("rescan_library_dir", { id }),
  cancelScan: () => invoke<void>("cancel_scan"),
  listItems: (kind: Kind, page: number, pageSize: number, sort: SortKey) =>
    invoke<{ items: ItemSummary[]; total: number }>("list_items", { kind, page, pageSize, sort }),
  getItem: (id: number) => invoke<ItemDetail>("get_item", { id }),
  markOpened: (id: number) => invoke<void>("mark_opened", { id }),
  /** 用 mpv 打开；startS 给了就从那一秒开始 */
  openExternal: (id: number, startS?: number) => invoke<void>("open_external", { id, startS: startS ?? null }),

  /** 继续阅读：读到一半的，最近读的在前 */
  continueItems: (kind: Kind, limit: number) => invoke<ItemSummary[]>("continue_items", { kind, limit }),
  /** 随机推荐，优先挑从没打开过的；exclude 里的不会被抽到 */
  randomItems: (kind: Kind, count: number, exclude: number[] = []) =>
    invoke<ItemSummary[]>("random_items", { kind, count, exclude }),
  /** 读到第几页（从 1 开始） */
  saveReadProgress: (id: number, page: number) => invoke<void>("save_read_progress", { id, page }),
  setMangaDirection: (id: number, direction: Direction) => invoke<void>("set_manga_direction", { id, direction }),
  /** 1–5 星；null = 清除 */
  setRating: (id: number, rating: number | null) => invoke<void>("set_rating", { id, rating }),
  showInFolder: (id: number) => invoke<void>("show_in_folder", { id }),

  /** 视频看到第几秒 */
  saveWatchProgress: (id: number, seconds: number) => invoke<void>("save_watch_progress", { id, seconds }),
  /** 相关视频（现在是同一个文件夹里的；M4/M5 有标签后改成按共同标签） */
  relatedItems: (id: number, limit: number) => invoke<ItemSummary[]>("related_items", { id, limit }),
  listMarkers: (itemId: number) => invoke<Marker[]>("list_markers", { itemId }),
  addMarker: (itemId: number, startS: number, endS: number | null, label: string) =>
    invoke<Marker>("add_marker", { itemId, startS, endS, label }),
  updateMarker: (id: number, startS: number, endS: number | null, label: string) =>
    invoke<Marker>("update_marker", { id, startS, endS, label }),
  deleteMarker: (id: number) => invoke<void>("delete_marker", { id }),

  /** 漫画（scope = manga）或视频那一边的标签 */
  listEntities: (scope: Kind, kind?: EntityKind) => invoke<Entity[]>("list_entities", { scope, kind: kind ?? null }),
  itemEntities: (itemId: number) => invoke<Entity[]>("item_entities", { itemId }),
  suggestEntities: (scope: Kind, kind: EntityKind, query: string, limit = 8) =>
    invoke<Entity[]>("suggest_entities", { scope, kind, query, limit }),
  createEntity: (scope: Kind, kind: EntityKind, names: NameInput[]) =>
    invoke<Entity>("create_entity", { scope, kind, names }),
  saveEntityNames: (id: number, names: NameInput[]) => invoke<Entity>("save_entity_names", { id, names }),
  /** 作品加上（linked = true）/ 拿掉一个标签 */
  linkEntity: (itemId: number, entityId: number, linked: boolean) =>
    invoke<void>("link_entity", { itemId, entityId, linked }),
  /** sources 合并进 target */
  mergeEntities: (target: number, sources: number[]) => invoke<Entity>("merge_entities", { target, sources }),
  deleteEntity: (id: number) => invoke<void>("delete_entity", { id }),
  itemTitles: (itemId: number) => invoke<Title[]>("item_titles", { itemId }),
  saveItemTitles: (itemId: number, titles: Title[]) => invoke<Title[]>("save_item_titles", { itemId, titles }),
  /** 补全罗马字，回传生成了几个 */
  regenRomaji: () => invoke<number>("regen_romaji"),
  search: (query: string, kind: Kind, limit = 300) =>
    invoke<{ entities: EntityHit[]; items: SearchItem[] }>("search", { query, kind, limit }),
  importFolderTags: (dirId: number) => invoke<FolderTagResult>("import_folder_tags", { dirId }),

  getEntities: (ids: number[]) => invoke<Entity[]>("get_entities", { ids }),
  filterItems: (query: FilterQuery, sort: SortKey, page: number, pageSize: number) =>
    invoke<{ items: ItemSummary[]; total: number }>("filter_items", { query, sort, page, pageSize }),
  listCollections: (kind: Kind) => invoke<CollectionInfo[]>("list_collections", { kind }),
  createCollection: (kind: Kind, name: string) => invoke<number>("create_collection", { kind, name }),
  createSmartCollection: (name: string, query: FilterQuery) => invoke<number>("create_smart_collection", { name, query }),
  updateSmartCollection: (id: number, query: FilterQuery) => invoke<void>("update_smart_collection", { id, query }),
  renameCollection: (id: number, smart: boolean, name: string) => invoke<void>("rename_collection", { id, smart, name }),
  deleteCollection: (id: number, smart: boolean) => invoke<void>("delete_collection", { id, smart }),
  reorderCollections: (order: { id: number; smart: boolean }[]) => invoke<void>("reorder_collections", { order }),
  itemCollections: (itemId: number) => invoke<number[]>("item_collections", { itemId }),
  setItemCollection: (itemId: number, collectionId: number, member: boolean) =>
    invoke<void>("set_item_collection", { itemId, collectionId, member }),
  collectionItems: (id: number, sort: SortKey | "collection", page: number, pageSize: number) =>
    invoke<{ items: ItemSummary[]; total: number }>("collection_items", { id, sort, page, pageSize }),
  removeFromCollection: (collectionId: number, itemIds: number[]) =>
    invoke<void>("remove_from_collection", { collectionId, itemIds }),
  randomCollectionItem: (id: number, smart: boolean) => invoke<number | null>("random_collection_item", { id, smart }),
  batchApply: (itemIds: number[], op: BatchOp) =>
    invoke<{ label: string; changed: number }>("batch_apply", { itemIds, op }),
  /** 撤销上一次批量操作，回传撤销的是什么（没有可以撤销的是 null） */
  undoBatch: () => invoke<string | null>("undo_batch"),
  pendingUndo: () => invoke<string | null>("pending_undo"),

  listSources: (itemId: number) => invoke<SourceInfo[]>("list_sources", { itemId }),
  /** 贴网址或编号；回传全部来源，和同网站同编号的其他作品（可能重复） */
  addSource: (itemId: number, text: string) =>
    invoke<{ sources: SourceInfo[]; duplicates: ItemSummary[] }>("add_source", { itemId, text }),
  removeSource: (id: number) => invoke<void>("remove_source", { id }),
  /** 按编号抓一部，回传「现在 vs 抓到的」（会等请求间隔，可能要几秒） */
  fetchProposal: (itemId: number) => invoke<Proposal>("fetch_proposal", { itemId }),
  applyFetch: (itemId: number, input: { titles: Title[]; entities: ApplyEntity[] }) =>
    invoke<number>("apply_fetch", { itemId, input }),
  /** 批量抓取（背景跑，进度用 onFetchProgress 收） */
  fetchBatch: (itemIds: number[]) => invoke<void>("fetch_batch", { itemIds }),
  cancelFetchBatch: () => invoke<void>("cancel_fetch_batch"),
  getFetchPrefs: () => invoke<FetchPrefs>("get_fetch_prefs"),
  openUrl: (url: string) => invoke<void>("open_url", { url }),
  fetchStatus: (itemIds: number[]) => invoke<FetchStatus[]>("fetch_status", { itemIds }),
  /** 「从库里移除」的作品（设置页可以恢复） */
  listHiddenItems: (kind: Kind) => invoke<(ItemSummary & { location: string })[]>("list_hidden_items", { kind }),
  unhideItems: (ids: number[]) => invoke<number>("unhide_items", { ids }),
  /** 标签页的「可能是同一个」：留 keep、把 merge 并进去 */
  mergeSuggestions: (scope: Kind) =>
    invoke<{ keep: Entity; merge: Entity; shared: number }[]>("merge_suggestions", { scope }),

  getSettings: () => invoke<Record<string, unknown>>("get_settings"),
  getAppInfo: () => invoke<AppInfo>("get_app_info"),
  /** key 只能是后端 SETTING_KEYS 里的（reader、home） */
  setSetting: (key: string, value: unknown) => invoke<void>("set_setting", { key, value }),
};

/** 订阅扫描进度（Rust 的 scan.rs 发出 `scan://progress` 事件） */
export function onScanProgress(callback: (progress: ScanProgress) => void): Promise<UnlistenFn> {
  return listen<ScanProgress>("scan://progress", (event) => callback(event.payload));
}

/** 批量抓资料的进度（Rust 的 commands::fetch_batch 发出 `fetch://progress` 事件） */
export function onFetchProgress(callback: (progress: FetchProgress) => void): Promise<UnlistenFn> {
  return listen<FetchProgress>("fetch://progress", (event) => callback(event.payload));
}

/**
 * `media` 协议的网址（Rust 的 protocol.rs）。
 * Windows（WebView2）上自定义协议要写成 `http://<协议名>.localhost/…`，其他系统是 `media://localhost/…`。
 * 不用 Tauri 的 convertFileSrc：它会把 `/` 编码成 `%2F`，路径就分不出段了。
 */
const MEDIA_BASE = navigator.userAgent.includes("Windows") ? "http://media.localhost/" : "media://localhost/";

export const media = {
  thumb: (id: number) => `${MEDIA_BASE}thumb/${id}`,
  /** n 从 1 开始 */
  page: (id: number, n: number) => `${MEDIA_BASE}item/${id}/page/${n}`,
  /** 第 n 页的小缩略图（第一次要时才生成） */
  pageThumb: (id: number, n: number) => `${MEDIA_BASE}item/${id}/pagethumb/${n}`,
  video: (id: number) => `${MEDIA_BASE}item/${id}/video`,
  /** 视频悬停预览的雪碧图（12 帧横排） */
  sprite: (id: number) => `${MEDIA_BASE}sprite/${id}`,
  /** 时间标记的截图；v 换了才会重新载入（标记改时间后图会变） */
  marker: (id: number, v = 0) => `${MEDIA_BASE}marker/${id}?v=${v}`,
};

/** 后端的错误是一句中文字符串；万一不是（例如前端自己的 bug），也转成字符串显示 */
export function errorText(error: unknown): string {
  return typeof error === "string" ? error : error instanceof Error ? error.message : String(error);
}
