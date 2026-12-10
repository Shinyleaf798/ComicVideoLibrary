import { useCallback, useEffect, useState } from "react";
import { GripVertical, Pencil, Plus, Shuffle, Sparkles, Trash2, X } from "lucide-react";
import { api, errorText, media, type CollectionInfo, type ItemSummary, type Kind } from "../api";
import { NameDialog } from "./FilterPage";
import ItemsGrid from "./ItemsGrid";
import Pagination from "./Pagination";
import Segmented from "./Segmented";

const PAGE_SIZE = 60;

/**
 * 收藏夹（设计稿 Collections.dc.html）：漫画、视频分开。
 * - 左边：收藏夹列表（普通 + 智能），**拖动可以调整顺序**，最下面「＋ 新建」
 * - 右边：选中的那个 —— 名称、数量、重命名 / 随机打开一部 / 删除，下面是作品
 * - 智能收藏夹点了直接打开筛选页（条件可以改，改完「更新这个智能收藏夹」）
 */
export default function CollectionsPage(props: {
  scope: Kind;
  onScope: (scope: Kind) => void;
  onOpen: (item: ItemSummary) => void;
  /** 打开智能收藏夹 = 打开筛选页 */
  onOpenSmart: (collection: CollectionInfo) => void;
}): React.JSX.Element {
  const { scope, onScope, onOpen, onOpenSmart } = props;
  const [list, setList] = useState<CollectionInfo[] | null>(null);
  const [currentId, setCurrentId] = useState<number | null>(null);
  const [items, setItems] = useState<{ items: ItemSummary[]; total: number } | null>(null);
  const [page, setPage] = useState(1);
  const [dialog, setDialog] = useState<"new" | "rename" | null>(null);
  /** 正在拖的那一个（`smart-id` 的写法，普通和智能的 id 可能一样） */
  const [dragging, setDragging] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const typeLabel = scope === "manga" ? "漫画" : "视频";

  const load = useCallback(() => {
    api.listCollections(scope).then(setList, (e: unknown) => setError(errorText(e)));
  }, [scope]);
  useEffect(load, [load]);

  // 普通收藏夹里只有普通的能「选中」看内容；没选或选的不见了就选第一个普通的
  const normal = (list ?? []).filter((c) => !c.smart);
  const current = normal.find((c) => c.id === currentId) ?? normal[0] ?? null;

  const loadItems = useCallback(() => {
    if (!current) return setItems(null);
    api.collectionItems(current.id, "collection", page, PAGE_SIZE).then(setItems, (e: unknown) => setError(errorText(e)));
  }, [current?.id, page]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(loadItems, [loadItems]);
  useEffect(() => setPage(1), [current?.id]);

  const run = async (action: () => Promise<unknown>): Promise<void> => {
    setError(null);
    try {
      await action();
      load();
    } catch (e) {
      setError(errorText(e));
    }
  };

  // 拖动排序：放下时把被拖的那个插到目标的位置，再把整个顺序存回去
  const drop = (targetIndex: number): void => {
    if (!list || dragging == null) return;
    const from = list.findIndex((c) => `${c.smart}-${c.id}` === dragging);
    if (from < 0 || from === targetIndex) return setDragging(null);
    const next = [...list];
    const [moved] = next.splice(from, 1);
    if (moved) next.splice(targetIndex, 0, moved);
    setList(next);
    setDragging(null);
    void run(() => api.reorderCollections(next.map((c) => ({ id: c.id, smart: c.smart }))));
  };

  const openRandom = async (c: CollectionInfo): Promise<void> => {
    const id = await api.randomCollectionItem(c.id, c.smart);
    if (id == null) return setError("这个收藏夹是空的");
    const item = await api.getItem(id);
    onOpen(item);
  };

  return (
    <main className="mx-auto flex max-w-[1200px] items-start gap-6 px-10 pt-7 pb-10">
      <aside className="sticky top-24 flex w-64 shrink-0 flex-col gap-2">
        <Segmented
          fill
          label="漫画还是视频的收藏夹"
          options={[
            ["manga", "漫画收藏夹"],
            ["video", "视频收藏夹"],
          ]}
          value={scope}
          onChange={onScope}
        />
        <ul className="flex flex-col gap-1">
          {(list ?? []).map((c, index) => {
            const key = `${c.smart}-${c.id}`;
            const selected = !c.smart && current?.id === c.id;
            return (
              <li
                key={key}
                draggable
                onDragStart={() => setDragging(key)}
                onDragOver={(e) => e.preventDefault()}
                onDrop={() => drop(index)}
                className={`group flex items-center gap-2 rounded-lg p-1.5 ${selected ? "bg-selected" : "hover:bg-panel"} ${
                  dragging === key ? "opacity-40" : ""
                }`}
              >
                <GripVertical className="size-3.5 shrink-0 cursor-grab text-ink-dim/40 group-hover:text-ink-dim" aria-hidden="true" />
                <button
                  type="button"
                  onClick={() => (c.smart ? onOpenSmart(c) : setCurrentId(c.id))}
                  className="flex min-w-0 flex-1 items-center gap-2.5 text-left"
                >
                  <span className={`relative shrink-0 overflow-hidden rounded bg-control ${scope === "manga" ? "h-12 w-8" : "h-8 w-14"}`}>
                    {c.coverIds[0] != null && (
                      <img src={media.thumb(c.coverIds[0])} alt="" loading="lazy" className="size-full object-cover" />
                    )}
                  </span>
                  <span className="min-w-0 flex-1">
                    <span className="flex items-center gap-1 truncate text-[13px] font-semibold">
                      {c.smart && <Sparkles className="size-3 shrink-0 text-marker" aria-label="智能收藏夹" />}
                      {c.name}
                    </span>
                    <span className="text-xs text-ink-dim">
                      {c.itemCount} {scope === "manga" ? "本" : "部"}
                      {c.smart && " · 按条件自动更新"}
                    </span>
                  </span>
                </button>
                {c.smart && (
                  <button
                    type="button"
                    onClick={() => {
                      if (window.confirm(`删除智能收藏夹「${c.name}」？（作品本身不受影响）`)) void run(() => api.deleteCollection(c.id, true));
                    }}
                    aria-label={`删除 ${c.name}`}
                    className="rounded p-1 text-ink-dim opacity-0 group-hover:opacity-100 hover:text-accent-hover"
                  >
                    <Trash2 className="size-3.5" aria-hidden="true" />
                  </button>
                )}
              </li>
            );
          })}
        </ul>
        <button
          type="button"
          onClick={() => setDialog("new")}
          className="flex h-9 items-center justify-center gap-1.5 rounded-lg border border-dashed border-border text-[13px] text-ink-dim hover:text-ink"
        >
          <Plus className="size-3.5" aria-hidden="true" />
          新建{typeLabel}收藏夹
        </button>
        <p className="px-1 text-[11px] leading-relaxed text-ink-dim">
          拖动可以调整顺序。智能收藏夹在多条件筛选页「保存为智能收藏夹」建立。
        </p>
      </aside>

      <section className="min-w-0 flex-1">
        {error && <p className="mb-4 rounded-lg bg-selected px-3 py-2 text-[13px] text-accent-hover">{error}</p>}
        {!current ? (
          <p className="py-16 text-center text-ink-dim">
            {list && list.length > 0 ? "选左边的收藏夹" : `还没有${typeLabel}收藏夹。点左边「新建」，或在作品详情页「加入收藏夹」。`}
          </p>
        ) : (
          <>
            <div className="mb-5 flex flex-wrap items-center justify-between gap-3">
              <div>
                <h1 className="text-[22px] font-bold">{current.name}</h1>
                <p className="text-[13px] text-ink-dim">
                  {current.itemCount} {scope === "manga" ? "本" : "部"}{typeLabel}
                </p>
              </div>
              <div className="flex gap-2">
                <button
                  type="button"
                  onClick={() => setDialog("rename")}
                  className="flex h-9 items-center gap-1.5 rounded-lg border border-border px-3 text-[13px] hover:bg-control"
                >
                  <Pencil className="size-3.5" aria-hidden="true" />
                  重命名
                </button>
                <button
                  type="button"
                  onClick={() => void openRandom(current).catch((e: unknown) => setError(errorText(e)))}
                  className="flex h-9 items-center gap-1.5 rounded-lg bg-accent px-3 text-[13px] font-semibold text-white hover:brightness-110"
                >
                  <Shuffle className="size-3.5" aria-hidden="true" />
                  随机打开一部
                </button>
                <button
                  type="button"
                  onClick={() => {
                    if (window.confirm(`删除收藏夹「${current.name}」？（里面的作品本身不受影响）`)) {
                      void run(() => api.deleteCollection(current.id, false));
                    }
                  }}
                  className="flex h-9 items-center gap-1.5 rounded-lg border border-border px-3 text-[13px] text-ink-dim hover:text-accent-hover"
                >
                  <Trash2 className="size-3.5" aria-hidden="true" />
                  删除收藏夹
                </button>
              </div>
            </div>
            {items && items.total === 0 ? (
              <p className="py-16 text-center text-ink-dim">这个收藏夹还是空的。在作品详情页按「加入收藏夹」，或在首页多选后一起加。</p>
            ) : (
              <ItemsGrid
                kind={scope}
                items={items?.items ?? []}
                onOpen={onOpen}
                animateKey={`${current.id}-${page}`}
                extra={(item) => (
                  <button
                    type="button"
                    onClick={() =>
                      void run(async () => {
                        await api.removeFromCollection(current.id, [item.id]);
                        loadItems();
                      })
                    }
                    className="flex items-center gap-1 self-start text-[11px] text-ink-dim hover:text-accent-hover"
                  >
                    <X className="size-3" aria-hidden="true" />
                    从收藏夹拿掉
                  </button>
                )}
              />
            )}
            <Pagination page={page} last={Math.ceil((items?.total ?? 0) / PAGE_SIZE)} onPage={setPage} />
          </>
        )}
      </section>

      {dialog === "new" && (
        <NameDialog
          title={`新建${typeLabel}收藏夹`}
          onClose={() => setDialog(null)}
          onSave={async (name) => {
            const id = await api.createCollection(scope, name);
            setDialog(null);
            setCurrentId(id);
            load();
          }}
        />
      )}
      {dialog === "rename" && current && (
        <NameDialog
          title="重命名收藏夹"
          initial={current.name}
          onClose={() => setDialog(null)}
          onSave={async (name) => {
            await api.renameCollection(current.id, false, name);
            setDialog(null);
            load();
          }}
        />
      )}
    </main>
  );
}
