import { useEffect, useState } from "react";
import { Loader2, X } from "lucide-react";
import { api, type FetchProgress } from "../api";
import { useFetchPrefs } from "../fetchPrefs";
import Modal from "./Modal";

/** 批量抓资料的进度条（顶栏下面一条），可以取消 */
export function FetchBanner(props: { progress: FetchProgress; onDismiss: () => void }): React.JSX.Element {
  const { progress: p, onDismiss } = props;
  const pct = p.total > 0 ? Math.round((p.done / p.total) * 100) : 0;
  return (
    // 固定在画面底部（有多选工具列时在它上面一排，高度由 BatchBar 设的 --batchbar-h 决定），捲到哪都看得到进度
    <div
      className="fixed inset-x-0 z-30 border-t border-black bg-panel/95 px-10 py-3 shadow-[0_-4px_12px_rgba(0,0,0,0.35)] backdrop-blur"
      style={{ bottom: "var(--batchbar-h, 0px)" }}
      role="status"
    >
      <div className="mx-auto flex max-w-[1200px] items-center gap-4">
        {p.running && <Loader2 className="size-4 shrink-0 animate-spin text-ink-dim" aria-hidden="true" />}
        <div className="min-w-0 flex-1">
          <div className="flex items-baseline gap-3">
            <span className="font-semibold">{p.running ? `正在按编号抓资料 ${p.done} / ${p.total}` : "抓资料完成"}</span>
            <span className="text-xs text-ink-dim">
              成功 {p.ok}
              {p.failed > 0 && ` · 失败 ${p.failed}`}
              {p.noId > 0 && ` · 没有编号 ${p.noId}`} · 每部至少间隔 3 秒，只补空的、不覆盖
            </span>
          </div>
          {p.running && (
            <div className="mt-2 h-1 rounded bg-border">
              <div className="h-1 rounded bg-accent transition-[width]" style={{ width: `${pct}%` }} />
            </div>
          )}
          {(p.current || p.message) && (
            <div className="mt-1 truncate text-xs text-ink-dim">{p.running ? p.current : p.message}</div>
          )}
        </div>
        {p.running ? (
          <button type="button" onClick={() => void api.cancelFetchBatch()} className="rounded-lg border border-border px-3 py-1.5 text-xs hover:bg-control">
            取消
          </button>
        ) : (
          <button type="button" onClick={onDismiss} aria-label="关闭" className="rounded-lg p-1.5 text-ink-dim hover:bg-control">
            <X className="size-4" aria-hidden="true" />
          </button>
        )}
      </div>
    </div>
  );
}

/**
 * 批量抓完：列出这次抓到的全部 tag（出现几次、中文对照），勾的会加进跳过清单（以后抓到也不要）。
 * 注意：这一批已经写进来的不会被拿掉 —— 要拿掉的话到标签页删除那个标签。
 */
export function FetchTagSummary(props: { tags: FetchProgress["tags"]; onClose: () => void }): React.JSX.Element {
  const { tags, onClose } = props;
  const [prefs, updatePrefs] = useFetchPrefs();
  const [skip, setSkip] = useState<Set<string>>(new Set());

  useEffect(() => {
    if (prefs) setSkip(new Set(prefs.skipTags.map((t) => t.toLowerCase())));
  }, [prefs]);

  const toggle = (name: string): void =>
    setSkip((old) => {
      const next = new Set(old);
      const key = name.toLowerCase();
      if (next.has(key)) next.delete(key);
      else next.add(key);
      return next;
    });

  const save = (): void => {
    // 清单里原本有、这次没出现的也要留着
    const others = (prefs?.skipTags ?? []).filter((t) => !tags.some((x) => x.name.toLowerCase() === t.toLowerCase()));
    const chosen = tags.filter((t) => skip.has(t.name.toLowerCase())).map((t) => t.name);
    updatePrefs({ skipTags: [...others, ...chosen] });
    onClose();
  };

  return (
    <Modal label="这次抓到的 tag" onClose={onClose} maxWidth="max-w-2xl">
      <div className="flex flex-col gap-3 overflow-y-auto p-6">
        <h2 className="text-lg font-bold">这次抓到的 tag（{tags.length} 种）</h2>
        <p className="text-[13px] text-ink-dim">
          勾的会加进跳过清单，以后抓到就不要。这一批已经写进来的不会自动拿掉（要拿掉到「标签」页删那个标签）。
        </p>
        <ul className="grid grid-cols-2 gap-x-6 gap-y-0.5">
          {tags.map((t) => (
            <li key={t.name}>
              <label className="flex cursor-pointer items-center gap-2 rounded px-1.5 py-1 text-[13px] hover:bg-control">
                <input type="checkbox" checked={skip.has(t.name.toLowerCase())} onChange={() => toggle(t.name)} className="accent-accent" />
                <span className="min-w-0 flex-1 truncate">
                  {t.name}
                  {t.zh && <span className="ml-1.5 text-ink-dim">{t.zh}</span>}
                </span>
                <span className="text-xs text-ink-dim">{t.count}</span>
              </label>
            </li>
          ))}
        </ul>
        <div className="flex justify-end gap-2">
          <button type="button" onClick={onClose} className="h-9 rounded-lg border border-border px-4 text-[13px] hover:bg-control">
            先不改
          </button>
          <button type="button" onClick={save} className="h-9 rounded-lg bg-accent px-4 text-[13px] font-semibold text-white">
            存成跳过清单
          </button>
        </div>
      </div>
    </Modal>
  );
}
