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

  getSettings: () => invoke<Record<string, unknown>>("get_settings"),
  getAppInfo: () => invoke<AppInfo>("get_app_info"),
  /** key 只能是后端 SETTING_KEYS 里的（reader、home） */
  setSetting: (key: string, value: unknown) => invoke<void>("set_setting", { key, value }),
};

/** 订阅扫描进度（Rust 的 scan.rs 发出 `scan://progress` 事件） */
export function onScanProgress(callback: (progress: ScanProgress) => void): Promise<UnlistenFn> {
  return listen<ScanProgress>("scan://progress", (event) => callback(event.payload));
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
