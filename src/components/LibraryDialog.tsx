import { useState } from "react";
import { FolderOpen, RefreshCw } from "lucide-react";
import { api, errorText, type Kind, type LibraryDir } from "../api";
import { formatDate } from "../format";
import Modal from "./Modal";

/**
 * 媒体库目录：加新目录（选文件夹 + 类型）、看已有目录的在线状态、重新扫描。
 * M0 的简化版；设计稿 ScanImport.dc.html 的「导入预览」在 M6 做。
 */
export default function LibraryDialog(props: {
  dirs: LibraryDir[];
  scanning: boolean;
  onClose: () => void;
  onStarted: () => void;
}): React.JSX.Element {
  const { dirs, scanning, onClose, onStarted } = props;
  const [path, setPath] = useState<string | null>(null);
  const [kind, setKind] = useState<Kind>("manga");
  const [error, setError] = useState<string | null>(null);

  const run = async (action: () => Promise<unknown>): Promise<void> => {
    setError(null);
    try {
      await action();
      onStarted();
    } catch (e) {
      setError(errorText(e));
    }
  };

  const pick = async (): Promise<void> => {
    try {
      const picked = await api.pickFolder();
      if (picked) setPath(picked);
    } catch (e) {
      setError(errorText(e));
    }
  };

  const kindButton = (value: Kind, label: string): React.JSX.Element => (
    <button
      type="button"
      onClick={() => setKind(value)}
      aria-pressed={kind === value}
      className={`rounded-md px-4 py-2 ${kind === value ? "bg-border text-ink" : "text-ink-dim hover:text-ink"}`}
    >
      {label}
    </button>
  );

  return (
    <Modal label="媒体库目录" onClose={onClose}>
      <div className="overflow-y-auto p-6">
        <h2 className="mb-5 text-lg font-semibold">添加目录</h2>
        <div className="flex flex-col gap-4">
          <div className="flex items-center gap-3">
            <button
              type="button"
              onClick={() => void pick()}
              className="flex h-10 shrink-0 items-center gap-2 rounded-lg border border-border bg-control px-4 hover:bg-border"
            >
              <FolderOpen className="size-4" aria-hidden="true" />
              选择文件夹…
            </button>
            <span className={`truncate ${path ? "text-ink" : "text-ink-dim"}`} title={path ?? undefined}>
              {path ?? "还没选"}
            </span>
          </div>
          <div className="flex items-center gap-3">
            <span className="text-ink-dim">里面放的是</span>
            <div className="flex gap-0.5 rounded-lg bg-control p-1">
              {kindButton("manga", "漫画")}
              {kindButton("video", "视频")}
            </div>
          </div>
          <p className="text-xs leading-relaxed text-ink-dim">
            漫画：每个直接放着图片的文件夹、每个 zip / cbz 算一部。视频：mp4、mkv、webm 等。
            <br />
            只读取，不会移动或改名任何文件。缩略图存在本机，硬盘拔掉后照样能浏览。
          </p>
          <div>
            <button
              type="button"
              disabled={!path || scanning}
              onClick={() => path && void run(() => api.addLibraryDir(path, kind))}
              className="h-10 rounded-lg bg-accent px-5 font-semibold text-white enabled:hover:brightness-110 disabled:opacity-40"
            >
              {scanning ? "正在扫描另一个目录…" : "加入并扫描"}
            </button>
          </div>
          {error && <p className="rounded-lg bg-selected px-3 py-2 text-accent-hover">{error}</p>}
        </div>

        {dirs.length > 0 && (
          <>
            <h2 className="mt-8 mb-3 text-lg font-semibold">已加入的目录</h2>
            <ul className="flex flex-col gap-2">
              {dirs.map((dir) => (
                <li key={dir.id} className="flex items-center gap-3 rounded-lg border border-control bg-bg px-4 py-3">
                  <span
                    className={`size-2 shrink-0 rounded-full ${dir.online ? "bg-online" : "bg-marker"}`}
                    title={dir.online ? "在线" : "离线（硬盘没接上）"}
                  />
                  <div className="min-w-0 flex-1">
                    <div className="truncate" title={dir.path}>
                      {dir.path}
                    </div>
                    <div className="text-xs text-ink-dim">
                      {dir.volumeLabel}
                      {dir.online ? "" : "（离线）"} · {dir.kind === "manga" ? "漫画" : "视频"} · {dir.itemCount} 部
                      {dir.missingCount > 0 && <span className="text-marker"> · {dir.missingCount} 部找不到文件</span>} · 上次扫描{" "}
                      {formatDate(dir.lastScanAt)}
                    </div>
                  </div>
                  <button
                    type="button"
                    disabled={scanning || !dir.online}
                    onClick={() => void run(() => api.rescanLibraryDir(dir.id))}
                    title={dir.online ? "重新扫描（只处理新加的和变动过的）" : `请接上「${dir.volumeLabel}」`}
                    className="flex items-center gap-1.5 rounded-lg border border-border px-3 py-1.5 text-xs enabled:hover:bg-control disabled:opacity-40"
                  >
                    <RefreshCw className={`size-3.5 ${dir.scanning ? "animate-spin" : ""}`} aria-hidden="true" />
                    {dir.scanning ? "扫描中" : "重新扫描"}
                  </button>
                </li>
              ))}
            </ul>
          </>
        )}
      </div>
    </Modal>
  );
}
