import { useEffect, useState } from "react";
import { Search } from "lucide-react";
import { api, errorText, media, type EntityHit, type Kind, type SearchItem } from "../api";
import { KIND_LABEL, displayName, secondaryName, useNameOrder } from "../names";
import { MangaCard, VideoCard } from "./Cards";
import Segmented from "./Segmented";

/**
 * 搜索结果页（设计稿 Search.dc.html）：
 * - 上面：名称对得上的作者 / 系列 / 角色 / 标签……，每张卡片带 4 个小封面
 * - 下面：作品（和首页一样的封面），每部标出为什么会搜到
 *
 * 规则在后端 names.rs / search.rs：大小写、全半角、片假名平假名、长音、罗马字拼法都不用管，
 * 人名前后顺序也不用管；`123456` 或 `#123456` 可以直接搜编号。
 */
export default function SearchPage(props: {
  query: string;
  kind: Kind;
  onKind: (kind: Kind) => void;
  onSearch: (query: string) => void;
  /** 点标签卡片：按这个标签筛选（比用名称再搜一次准） */
  onOpenEntity: (entity: EntityHit) => void;
  onOpen: (item: SearchItem) => void;
}): React.JSX.Element {
  const { query, kind, onKind, onOpenEntity, onOpen } = props;
  const [result, setResult] = useState<{ entities: EntityHit[]; items: SearchItem[] } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [order] = useNameOrder();

  useEffect(() => {
    let stale = false;
    setResult(null);
    api.search(query, kind).then(
      (r) => !stale && setResult(r),
      (e: unknown) => !stale && setError(errorText(e)),
    );
    return () => {
      stale = true;
    };
  }, [query, kind]);

  const isManga = kind === "manga";
  return (
    <main className="mx-auto max-w-[1200px] px-10 pt-7 pb-10">
      <div className="mb-6 flex flex-wrap items-center justify-between gap-4">
        <h1 className="flex items-center gap-2 text-[22px] font-bold">
          <Search className="size-5 text-ink-dim" aria-hidden="true" />「{query}」
          {result && (
            <span className="text-sm font-normal text-ink-dim">
              {result.entities.length > 0 && `${result.entities.length} 个标签 · `}
              {result.items.length} {isManga ? "本" : "部"}
            </span>
          )}
        </h1>
        <Segmented
          label="搜漫画还是视频"
          options={[
            ["manga", "漫画"],
            ["video", "视频"],
          ]}
          value={kind}
          onChange={onKind}
        />
      </div>

      {error && <p className="mb-4 rounded-lg bg-selected px-3 py-2 text-accent-hover">{error}</p>}
      {!result && !error && <p className="text-ink-dim">搜索中…</p>}

      {result && result.entities.length > 0 && (
        <section className="mb-9">
          <h2 className="mb-3 text-base font-bold">
            作者 / 系列 / 标签 <span className="text-[13px] font-normal text-ink-dim">点了只看这个</span>
          </h2>
          <div className="grid grid-cols-[repeat(auto-fill,minmax(260px,1fr))] gap-3">
            {result.entities.map((e) => {
              const name = displayName(e, order);
              const other = secondaryName(e, order);
              return (
                <button
                  key={e.id}
                  type="button"
                  onClick={() => onOpenEntity(e)}
                  className="flex flex-col gap-2.5 rounded-[10px] border border-control bg-panel p-3 text-left hover:border-border"
                >
                  <span className="flex items-baseline gap-2">
                    <span className="rounded bg-control px-1.5 py-0.5 text-[11px] text-ink-dim">{KIND_LABEL[e.kind]}</span>
                    <span className="min-w-0 flex-1 truncate font-semibold">{name}</span>
                    <span className="text-xs text-ink-dim">{e.itemCount} 部</span>
                  </span>
                  {other && <span className="-mt-1.5 truncate text-xs text-ink-dim">{other}</span>}
                  <span className="grid grid-cols-4 gap-1.5">
                    {e.coverIds.map((id) => (
                      <span key={id} className={`overflow-hidden rounded bg-control ${isManga ? "aspect-[1/1.414]" : "aspect-video"}`}>
                        <img src={media.thumb(id)} alt="" loading="lazy" className={`size-full ${isManga ? "object-contain" : "object-cover"}`} />
                      </span>
                    ))}
                  </span>
                  <span className="text-[11px] text-marker">{e.reason}</span>
                </button>
              );
            })}
          </div>
        </section>
      )}

      {result && result.items.length === 0 && result.entities.length === 0 && (
        <div className="mt-16 text-center text-ink-dim">
          <p>没有找到。</p>
          <p className="mt-2 text-[13px]">
            中文、日文、英文、罗马字都可以搜；拼法、大小写、片假名平假名不用管，人名前后顺序也不用管。
            也可以直接搜编号，例如 <span className="font-mono">123456</span>。
          </p>
        </div>
      )}

      {result && result.items.length > 0 && (
        <section>
          <h2 className="mb-3 text-base font-bold">{isManga ? "漫画" : "视频"}</h2>
          <div
            className={`grid ${
              isManga ? "grid-cols-[repeat(auto-fill,minmax(160px,1fr))] gap-4" : "grid-cols-[repeat(auto-fill,minmax(260px,1fr))] gap-x-4 gap-y-6"
            }`}
          >
            {result.items.map((item) => (
              <div key={item.id} className="flex min-w-0 flex-col gap-1.5">
                {isManga ? (
                  <MangaCard item={item} onOpen={() => onOpen(item)} />
                ) : (
                  <VideoCard item={item} onOpen={() => onOpen(item)} />
                )}
                <span className="truncate text-[11px] text-marker" title={item.reason}>
                  {item.reason}
                </span>
              </div>
            ))}
          </div>
        </section>
      )}
    </main>
  );
}
