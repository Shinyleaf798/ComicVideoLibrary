import { useEffect, useState } from "react";
import { Copy, ExternalLink, Plus, X } from "lucide-react";
import { api, errorText, type ItemSummary, type SourceInfo } from "../api";
import { formatDate } from "../format";

/**
 * 详情页的「来源」（设计稿 MangaDetail / VideoDetail 的来源那一栏）：
 * 网站 · 编号 · 下载日期 · 打开网页 · 复制编号；下面贴网址或编号就能加一个（自动认出网站）。
 * 同网站同编号已经有别的作品 → 提示可能重复。
 */
export default function SourcesSection(props: {
  itemId: number;
  /** 来源变了（抓资料按钮要不要能按） */
  onChange?: (sources: SourceInfo[]) => void;
  onOpen: (item: ItemSummary) => void;
}): React.JSX.Element {
  const { itemId, onChange, onOpen } = props;
  const [sources, setSources] = useState<SourceInfo[]>([]);
  const [text, setText] = useState("");
  const [duplicates, setDuplicates] = useState<ItemSummary[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [copied, setCopied] = useState<number | null>(null);

  const set = (list: SourceInfo[]): void => {
    setSources(list);
    onChange?.(list);
  };
  useEffect(() => {
    api.listSources(itemId).then(set, console.error);
  }, [itemId]); // eslint-disable-line react-hooks/exhaustive-deps

  const add = async (): Promise<void> => {
    if (!text.trim()) return;
    setError(null);
    try {
      const r = await api.addSource(itemId, text.trim());
      set(r.sources);
      setDuplicates(r.duplicates);
      setText("");
    } catch (e) {
      setError(errorText(e));
    }
  };

  return (
    <div className="col-span-full">
      <div className="text-xs text-ink-dim">来源</div>
      <div className="mt-1 flex flex-col gap-1.5">
        {sources.length === 0 && <span className="text-ink-dim">还没有</span>}
        {sources.map((s) => (
          <div key={s.id} className="group flex flex-wrap items-center gap-2">
            <span className="rounded bg-control px-1.5 py-0.5 text-xs">{s.site}</span>
            <span className="font-mono">#{s.externalId}</span>
            {s.downloadedAt && <span className="text-xs text-ink-dim">加入于 {formatDate(s.downloadedAt).slice(0, 10)}</span>}
            {s.url && (
              <button
                type="button"
                onClick={() => api.openUrl(s.url ?? "").catch((e: unknown) => setError(errorText(e)))}
                className="flex items-center gap-1 text-xs text-accent hover:text-accent-hover"
              >
                <ExternalLink className="size-3" aria-hidden="true" />
                打开网页
              </button>
            )}
            <button
              type="button"
              onClick={() => {
                void navigator.clipboard.writeText(s.externalId);
                setCopied(s.id);
                window.setTimeout(() => setCopied(null), 1500);
              }}
              className="flex items-center gap-1 text-xs text-ink-dim hover:text-ink"
            >
              <Copy className="size-3" aria-hidden="true" />
              {copied === s.id ? "已复制" : "复制编号"}
            </button>
            <button
              type="button"
              onClick={() =>
                api.removeSource(s.id).then(
                  () => set(sources.filter((x) => x.id !== s.id)),
                  (e: unknown) => setError(errorText(e)),
                )
              }
              aria-label="删除这个来源"
              className="rounded p-0.5 text-ink-dim opacity-0 group-hover:opacity-100 hover:text-accent-hover"
            >
              <X className="size-3.5" aria-hidden="true" />
            </button>
          </div>
        ))}
        <div className="flex max-w-md items-center gap-2">
          <input
            value={text}
            onChange={(e) => setText(e.target.value)}
            onKeyDown={(e) => e.key === "Enter" && void add()}
            placeholder="＋ 添加来源：贴网址或编号（123456 / ABC-123）"
            aria-label="添加来源"
            className="h-8 min-w-0 flex-1 rounded-md border border-dashed border-border bg-transparent px-2 text-[13px] outline-none focus:border-solid focus:border-accent"
          />
          {text.trim() && (
            <button type="button" onClick={() => void add()} className="flex h-8 items-center gap-1 rounded-md bg-accent px-2.5 text-xs font-semibold text-white">
              <Plus className="size-3" aria-hidden="true" />
              加
            </button>
          )}
        </div>
        {duplicates.length > 0 && (
          <div className="rounded-lg border border-[#5c4a1f] bg-[#2a2314] px-3 py-2 text-[13px] text-marker">
            同网站同编号的还有：
            {duplicates.map((d) => (
              <button key={d.id} type="button" onClick={() => onOpen(d)} className="ml-2 underline hover:text-ink">
                {d.title}
              </button>
            ))}
            （可能是重复的）
          </div>
        )}
        {error && <p className="text-[13px] text-accent-hover">{error}</p>}
      </div>
    </div>
  );
}
