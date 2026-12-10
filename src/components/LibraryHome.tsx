import { useEffect, useState } from "react";
import { api, errorText, type ItemSummary, type Kind, type SortKey } from "../api";
import { MangaCard, VideoCard } from "./Cards";
import Pagination from "./Pagination";

const PAGE_SIZE = 60;
const SORTS: { key: SortKey; label: string }[] = [
  { key: "added", label: "最新添加" },
  { key: "opened", label: "最常打开" },
  { key: "title", label: "标题" },
];

/**
 * 漫画 / 视频首页的网格部分。「继续阅读」「随机推荐」在 M2 / M3 加。
 * `reloadKey` 变了就重新查（扫描进行中会定时变，网格边扫边长出来）。
 */
export default function LibraryHome(props: {
  kind: Kind;
  reloadKey: number;
  onOpen: (item: ItemSummary) => void;
  onAddDir: () => void;
}): React.JSX.Element {
  const { kind, reloadKey, onOpen, onAddDir } = props;
  const [sort, setSort] = useState<SortKey>("added");
  const [page, setPage] = useState(1);
  const [data, setData] = useState<{ items: ItemSummary[]; total: number } | null>(null);
  const [error, setError] = useState<string | null>(null);

  // 切换漫画 / 视频或排序时回到第 1 页
  useEffect(() => setPage(1), [kind, sort]);

  useEffect(() => {
    let stale = false; // 快速连点时，晚回来的旧结果不要盖掉新的
    api
      .listItems(kind, page, PAGE_SIZE, sort)
      .then((result) => {
        if (!stale) {
          setData(result);
          setError(null);
        }
      })
      .catch((e: unknown) => !stale && setError(errorText(e)));
    return () => {
      stale = true;
    };
  }, [kind, page, sort, reloadKey]);

  const goPage = (n: number): void => {
    setPage(n);
    window.scrollTo({ top: 0 });
  };

  const label = kind === "manga" ? "漫画" : "视频";
  const unit = kind === "manga" ? "本" : "部";
  const total = data?.total ?? 0;

  return (
    <main className="mx-auto max-w-[1200px] px-10 pt-7 pb-10">
      <div className="mb-5 flex flex-wrap items-center justify-between gap-4">
        <h1 className="text-[22px] font-bold">
          {label}{" "}
          <span className="text-sm font-normal text-ink-dim">
            共 {total} {unit}
          </span>
        </h1>
        <div className="flex gap-0.5 rounded-lg bg-[#333333] p-[3px] text-[13px]">
          {SORTS.map((s) => (
            <button
              key={s.key}
              type="button"
              onClick={() => setSort(s.key)}
              aria-pressed={sort === s.key}
              className={`rounded-md px-3 py-1.5 ${sort === s.key ? "bg-border text-ink" : "text-ink-dim hover:text-ink"}`}
            >
              {s.label}
            </button>
          ))}
        </div>
      </div>

      {error && <p className="mb-4 rounded-lg bg-selected px-3 py-2 text-accent-hover">{error}</p>}

      {data && total === 0 ? (
        <div className="mt-20 flex flex-col items-center gap-4 text-ink-dim">
          <p>还没有{label}。加入一个放{label}的文件夹，扫描完就会出现在这里。</p>
          <button type="button" onClick={onAddDir} className="h-10 rounded-lg bg-accent px-5 font-semibold text-white hover:brightness-110">
            ＋ 添加目录
          </button>
        </div>
      ) : kind === "manga" ? (
        <div className="grid grid-cols-[repeat(auto-fill,minmax(160px,1fr))] gap-4">
          {data?.items.map((item) => <MangaCard key={item.id} item={item} onOpen={() => onOpen(item)} />)}
        </div>
      ) : (
        <div className="grid grid-cols-[repeat(auto-fill,minmax(260px,1fr))] gap-x-4 gap-y-6">
          {data?.items.map((item) => <VideoCard key={item.id} item={item} onOpen={() => onOpen(item)} />)}
        </div>
      )}

      <Pagination page={page} last={Math.ceil(total / PAGE_SIZE)} onPage={goPage} />
    </main>
  );
}
