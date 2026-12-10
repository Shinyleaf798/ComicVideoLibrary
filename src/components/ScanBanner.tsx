import { X } from "lucide-react";
import { api, type ScanProgress } from "../api";

/** 扫描进度条（顶栏下面一条）。扫描结束后显示结果，可以关掉 */
export default function ScanBanner(props: { progress: ScanProgress; onDismiss: () => void }): React.JSX.Element {
  const { progress: p, onDismiss } = props;
  const running = p.phase === "discover" || p.phase === "process";
  const pct = p.total > 0 ? Math.round((p.done / p.total) * 100) : 0;

  // 只列出不是 0 的项目（「新增」和「没变」一定列）
  const parts: [string, number, boolean][] = [
    ["新增", p.added, true],
    ["搬过位置", p.moved, false],
    ["内容变了", p.updated, false],
    ["可能重复", p.duplicates, false],
    ["找不到了", p.missing, false],
    ["没变", p.skipped, true],
    ["失败", p.failed, false],
  ];
  const summary = parts
    .filter(([, n, always]) => always || n > 0)
    .map(([label, n]) => `${label} ${n}`)
    .join(" · ");
  const title = {
    discover: "正在找文件…",
    process: `正在处理 ${p.done} / ${p.total}`,
    done: "扫描完成",
    cancelled: "扫描已取消",
    error: "扫描出错",
  }[p.phase];

  return (
    <div className="border-b border-black bg-panel px-10 py-3" role="status">
      <div className="mx-auto flex max-w-[1200px] items-center gap-4">
        <div className="min-w-0 flex-1">
          <div className="flex items-baseline gap-3">
            <span className="font-semibold">{title}</span>
            <span className="text-xs text-ink-dim">{summary}</span>
          </div>
          {running && (
            <div className="mt-2 h-1 rounded bg-border">
              <div className="h-1 rounded bg-accent transition-[width]" style={{ width: `${pct}%` }} />
            </div>
          )}
          {(p.current || p.message) && (
            <div className="mt-1 truncate text-xs text-ink-dim" title={p.message ?? p.current}>
              {p.message ?? p.current}
            </div>
          )}
        </div>
        {running ? (
          <button
            type="button"
            onClick={() => void api.cancelScan()}
            className="rounded-lg border border-border px-3 py-1.5 text-xs hover:bg-control"
          >
            取消
          </button>
        ) : (
          <button type="button" onClick={onDismiss} aria-label="关闭扫描结果" className="rounded-lg p-1.5 text-ink-dim hover:bg-control">
            <X className="size-4" aria-hidden="true" />
          </button>
        )}
      </div>
    </div>
  );
}
