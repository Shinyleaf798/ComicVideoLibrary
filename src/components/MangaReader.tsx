import { useCallback, useEffect, useState } from "react";
import { X } from "lucide-react";
import { api, errorText, media, type ItemDetail } from "../api";

/**
 * 漫画阅读器（M0 版）：单页、右→左（日漫）、适合高度。
 * 用来验证 `media://item/{id}/page/{n}` 能从图片文件夹和 cbz 读页。
 * 双页 / 条漫 / 方向切换 / 保存进度在 M2 做（设计稿 Reader.dc.html）。
 *
 * 右→左：点画面**左半边**或按 ← 是下一页；进度条也从右往左长。
 */
export default function MangaReader(props: { id: number; onClose: () => void }): React.JSX.Element {
  const { id, onClose } = props;
  const [item, setItem] = useState<ItemDetail | null>(null);
  const [page, setPage] = useState(1);
  const [error, setError] = useState<string | null>(null);
  const total = item?.pageCount ?? 0;

  useEffect(() => {
    api.getItem(id).then(setItem, (e: unknown) => setError(errorText(e)));
    void api.markOpened(id);
  }, [id]);

  const go = useCallback((delta: number) => setPage((p) => Math.min(Math.max(1, p + delta), Math.max(1, total))), [total]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent): void => {
      if (event.key === "Escape") onClose();
      else if (event.key === "ArrowLeft" || event.key === " ") go(1);
      else if (event.key === "ArrowRight") go(-1);
      else return;
      event.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [go, onClose]);

  // 预载下一页，翻页时不用等
  useEffect(() => {
    if (item && page < total) new Image().src = media.page(item.id, page + 1);
  }, [item, page, total]);

  return (
    <div className="fixed inset-0 z-40 flex flex-col bg-black" role="dialog" aria-label="漫画阅读器">
      <div className="flex items-center gap-4 bg-topbar px-5 py-2.5 text-sm">
        <span className="min-w-0 flex-1 truncate">{item?.title}</span>
        <span className="tabular-nums text-ink-dim">
          {page} / {total || "…"}
        </span>
        <button type="button" onClick={onClose} aria-label="关闭阅读器" title="关闭（Esc）" className="rounded p-1 hover:bg-control">
          <X className="size-4" aria-hidden="true" />
        </button>
      </div>

      <div className="relative min-h-0 flex-1">
        {error || (item && !item.online) ? (
          <p className="p-10 text-center text-marker">{error ?? (item?.missing ? "上次扫描时找不到这个文件（搬走或删掉了）" : `请接上「${item?.volumeLabel}」`)}</p>
        ) : (
          item && <img key={page} src={media.page(item.id, page)} alt={`第 ${page} 页`} className="size-full object-contain" />
        )}
        {/* 左右两半各一块透明的点击区 */}
        <button type="button" aria-label="下一页" onClick={() => go(1)} className="absolute inset-y-0 left-0 w-1/2 cursor-w-resize" />
        <button type="button" aria-label="上一页" onClick={() => go(-1)} className="absolute inset-y-0 right-0 w-1/2 cursor-e-resize" />
      </div>

      {/* 右→左：进度从右边开始长 */}
      <div className="flex h-1 justify-end bg-border">
        <div className="h-1 bg-accent" style={{ width: total ? `${(page / total) * 100}%` : 0 }} />
      </div>
    </div>
  );
}
