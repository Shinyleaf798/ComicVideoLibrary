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
  path: string;
  kind: Kind;
  online: boolean;
  itemCount: number;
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
  /** 所在的硬盘现在有没有接上 */
  online: boolean;
  pageCount: number | null;
  readPage: number | null;
  durationS: number | null;
  width: number | null;
  height: number | null;
}

export interface ItemDetail extends ItemSummary {
  path: string;
  size: number;
  fingerprint: string;
  codec: string | null;
  playableInline: boolean | null;
  addedAt: number;
  openCount: number;
}

export interface ScanProgress {
  dirId: number;
  phase: "discover" | "process" | "done" | "cancelled" | "error";
  done: number;
  total: number;
  current: string;
  added: number;
  updated: number;
  skipped: number;
  failed: number;
  message: string | null;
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
  video: (id: number) => `${MEDIA_BASE}item/${id}/video`,
};

/** 后端的错误是一句中文字符串；万一不是（例如前端自己的 bug），也转成字符串显示 */
export function errorText(error: unknown): string {
  return typeof error === "string" ? error : error instanceof Error ? error.message : String(error);
}
