import { useEffect, useState } from "react";
import { MinusCircle, Plus, Star, X } from "lucide-react";
import { api, errorText, type Entity, type FilterQuery, type ItemSummary, type SortKey } from "../api";
import { KINDS_FOR, KIND_LABEL, conditionText, displayName, useNameOrder } from "../names";
import EntityPicker from "./EntityPicker";
import ItemsGrid from "./ItemsGrid";
import Modal from "./Modal";
import Pagination from "./Pagination";
import Segmented from "./Segmented";

const PAGE_SIZE = 60;
const SORTS: [SortKey, string][] = [
  ["added", "最新添加"],
  ["opened", "最常打开"],
  ["title", "标题"],
];
/** 视频时长的选项：[最短, 最长]（秒） */
const DURATIONS: [string, string, number | null, number | null][] = [
  ["any", "不限", null, null],
  ["short", "10 分钟内", null, 600],
  ["mid", "10–30 分钟", 600, 1800],
  ["long", "30–60 分钟", 1800, 3600],
  ["xl", "1 小时以上", 3600, null],
];
const QUALITIES: [number, string][] = [
  [0, "不限"],
  [700, "720p 以上"],
  [1000, "1080p 以上"],
  [2000, "4K"],
];

/**
 * 多条件筛选（设计稿 Filter.dc.html / VideoFilter.dc.html）。
 * 条件一改就重新筛（不用按「搜索」）。条件写法会同步到顶栏的搜索框（`onSyntax`）。
 * 从智能收藏夹打开的（`smartId`）可以「更新这个智能收藏夹」。
 */
export default function FilterPage(props: {
  query: FilterQuery;
  /** 从哪个智能收藏夹打开的 */
  smartId?: number;
  smartName?: string;
  onChange: (query: FilterQuery) => void;
  onOpen: (item: ItemSummary) => void;
  onSyntax: (text: string) => void;
}): React.JSX.Element {
  const { query, smartId, smartName, onChange, onOpen, onSyntax } = props;
  const [entities, setEntities] = useState<Map<number, Entity>>(new Map());
  const [data, setData] = useState<{ items: ItemSummary[]; total: number } | null>(null);
  const [sort, setSort] = useState<SortKey>("added");
  const [page, setPage] = useState(1);
  const [picking, setPicking] = useState<"include" | "exclude" | null>(null);
  const [saving, setSaving] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [order] = useNameOrder();
  const isVideo = query.kind === "video";
  const queryKey = JSON.stringify(query);

  // 条件里的标签资料（显示名称用）
  useEffect(() => {
    const ids = [...query.include, ...query.exclude];
    api.getEntities(ids).then((list) => setEntities(new Map(list.map((e) => [e.id, e]))), console.error);
  }, [queryKey]); // eslint-disable-line react-hooks/exhaustive-deps

  // 条件写法同步到顶栏搜索框：作者:某人  作品:FGO  -标签:全彩
  useEffect(() => {
    const text = [
      ...query.include.map((id) => entities.get(id)).filter((e): e is Entity => !!e).map((e) => conditionText(e, order)),
      ...query.exclude.map((id) => entities.get(id)).filter((e): e is Entity => !!e).map((e) => conditionText(e, order, true)),
    ].join("  ");
    onSyntax(text);
  }, [entities, queryKey, order]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => setPage(1), [queryKey, sort]);

  useEffect(() => {
    let stale = false;
    api.filterItems(query, sort, page, PAGE_SIZE).then(
      (r) => !stale && setData(r),
      (e: unknown) => !stale && setError(errorText(e)),
    );
    return () => {
      stale = true;
    };
  }, [queryKey, sort, page]); // eslint-disable-line react-hooks/exhaustive-deps

  const update = (patch: Partial<FilterQuery>): void => onChange({ ...query, ...patch });
  const remove = (id: number): void =>
    update({ include: query.include.filter((x) => x !== id), exclude: query.exclude.filter((x) => x !== id) });

  const chip = (id: number, exclude: boolean): React.JSX.Element => {
    const e = entities.get(id);
    return (
      <span
        key={`${exclude ? "-" : "+"}${id}`}
        className={`flex items-center gap-1.5 rounded-md border py-1 pr-1 pl-2.5 text-[13px] ${
          exclude ? "border-border bg-control text-ink-dim line-through decoration-ink-dim/60" : "border-[#5c2a36] bg-[#3d1f27] text-accent-hover"
        }`}
      >
        <span className="text-[11px] no-underline opacity-80">{e ? KIND_LABEL[e.kind] : ""}</span>
        {e ? displayName(e, order) : "…"}
        <button type="button" onClick={() => remove(id)} aria-label="去掉这个条件" className="rounded p-0.5 hover:bg-black/20">
          <X className="size-3" aria-hidden="true" />
        </button>
      </span>
    );
  };

  const duration = DURATIONS.find(([, , min, max]) => (query.minDurationS ?? null) === min && (query.maxDurationS ?? null) === max)?.[0] ?? "any";
  const total = data?.total ?? 0;

  return (
    <main className="mx-auto max-w-[1200px] px-10 pt-7 pb-10">
      <div className="mb-4 flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-[22px] font-bold">
            {smartName ? `智能收藏夹「${smartName}」` : isVideo ? "视频多条件筛选" : "多条件筛选"}{" "}
            <span className="text-sm font-normal text-ink-dim">
              找到 {total} {isVideo ? "个" : "部"}
            </span>
          </h1>
          <p className="mt-1 text-[13px] text-ink-dim">点 ✕ 去掉一个条件，结果马上更新</p>
        </div>
        <div className="flex gap-2">
          {smartId != null && (
            <button
              type="button"
              onClick={() =>
                api.updateSmartCollection(smartId, query).then(() => setNotice("智能收藏夹已更新"), (e: unknown) => setError(errorText(e)))
              }
              className="flex h-9 items-center gap-1.5 rounded-lg bg-accent px-3 text-[13px] font-semibold text-white hover:brightness-110"
            >
              更新这个智能收藏夹
            </button>
          )}
          <button
            type="button"
            onClick={() => setSaving(true)}
            className="flex h-9 items-center gap-1.5 rounded-lg border border-border px-3 text-[13px] hover:bg-control"
          >
            <Star className="size-3.5" aria-hidden="true" />
            {smartId != null ? "另存为新的智能收藏夹" : "保存为智能收藏夹"}
          </button>
        </div>
      </div>

      <section className="mb-6 flex flex-col gap-3 rounded-[10px] border border-control bg-panel p-4">
        <div className="flex flex-wrap items-center gap-2">
          {query.include.map((id) => chip(id, false))}
          {query.exclude.map((id) => chip(id, true))}
          {query.include.length + query.exclude.length === 0 && <span className="text-[13px] text-ink-dim">还没有条件（现在是全部）</span>}
          <button
            type="button"
            onClick={() => setPicking("include")}
            className="flex h-8 items-center gap-1 rounded-md border border-dashed border-border px-2.5 text-[13px] text-ink-dim hover:text-ink"
          >
            <Plus className="size-3.5" aria-hidden="true" />
            添加条件
          </button>
          <button
            type="button"
            onClick={() => setPicking("exclude")}
            className="flex h-8 items-center gap-1 rounded-md border border-dashed border-border px-2.5 text-[13px] text-ink-dim hover:text-ink"
          >
            <MinusCircle className="size-3.5" aria-hidden="true" />
            排除条件
          </button>
        </div>
        <div className="flex flex-wrap items-center gap-3 text-[13px]">
          <span className="text-ink-dim">条件之间：</span>
          <Segmented
            options={[
              ["all", "全部满足"],
              ["kindAny", "同类任一满足"],
            ]}
            value={query.mode}
            onChange={(mode) => update({ mode })}
          />
          <span className="text-xs text-ink-dim">
            {query.mode === "all" ? "每个条件都要有" : "同一类（例如两个作者）有一个就行，不同类之间仍然都要有"}
          </span>
        </div>
        {isVideo && (
          <div className="flex flex-wrap items-center gap-x-5 gap-y-3 text-[13px]">
            <span className="flex items-center gap-2">
              <span className="text-ink-dim">时长</span>
              <Segmented
                size="sm"
                options={DURATIONS.map(([key, label]) => [key, label] as const)}
                value={duration}
                onChange={(key) => {
                  const d = DURATIONS.find(([k]) => k === key);
                  update({ minDurationS: d?.[2] ?? null, maxDurationS: d?.[3] ?? null });
                }}
              />
            </span>
            <span className="flex items-center gap-2">
              <span className="text-ink-dim">画质</span>
              <Segmented size="sm" options={QUALITIES} value={query.minHeight ?? 0} onChange={(h) => update({ minHeight: h || null })} />
            </span>
            <label className="flex cursor-pointer items-center gap-2">
              <input
                type="checkbox"
                checked={query.hasMarkers ?? false}
                onChange={(e) => update({ hasMarkers: e.target.checked })}
                className="accent-accent"
              />
              只看有时间标记的
            </label>
          </div>
        )}
      </section>

      {notice && <p className="mb-4 rounded-lg bg-[#16261b] px-3 py-2 text-[13px] text-online">{notice}</p>}
      {error && <p className="mb-4 rounded-lg bg-selected px-3 py-2 text-[13px] text-accent-hover">{error}</p>}

      <div className="mb-4 flex justify-end">
        <Segmented label="排序" options={SORTS} value={sort} onChange={setSort} />
      </div>
      {data && total === 0 ? (
        <p className="py-16 text-center text-ink-dim">没有符合全部条件的。试试去掉一个条件，或改成「同类任一满足」。</p>
      ) : (
        <ItemsGrid kind={query.kind} items={data?.items ?? []} onOpen={onOpen} animateKey={`${queryKey}|${sort}|${page}`} />
      )}
      <Pagination
        page={page}
        last={Math.ceil(total / PAGE_SIZE)}
        onPage={(n) => {
          setPage(n);
          window.scrollTo({ top: 0 });
        }}
      />

      {picking && (
        <Modal label={picking === "include" ? "添加条件" : "排除条件"} onClose={() => setPicking(null)} maxWidth="max-w-md">
          <div className="p-5">
            <h2 className="mb-3 text-base font-bold">{picking === "include" ? "添加条件" : "排除条件（有这个的不要）"}</h2>
            <EntityPicker
              scope={query.kind}
              kinds={KINDS_FOR[query.kind]}
              exclude={[...query.include, ...query.exclude]}
              onPick={(e) => {
                setEntities((m) => new Map(m).set(e.id, e));
                if (picking === "include") update({ include: [...query.include, e.id] });
                else update({ exclude: [...query.exclude, e.id] });
                setPicking(null);
              }}
            />
          </div>
        </Modal>
      )}
      {saving && (
        <NameDialog
          title="保存为智能收藏夹"
          hint="存的是这组条件：以后加了符合条件的新作品，会自动出现在里面。"
          onClose={() => setSaving(false)}
          onSave={async (name) => {
            await api.createSmartCollection(name, query);
            setSaving(false);
            setNotice(`已保存为智能收藏夹「${name}」，在「收藏夹」里可以找到`);
          }}
        />
      )}
    </main>
  );
}

/** 问一个名字（新建收藏夹、改名、保存智能收藏夹共用） */
export function NameDialog(props: {
  title: string;
  hint?: string;
  initial?: string;
  onClose: () => void;
  onSave: (name: string) => Promise<void>;
}): React.JSX.Element {
  const { title, hint, initial = "", onClose, onSave } = props;
  const [name, setName] = useState(initial);
  const [error, setError] = useState<string | null>(null);
  const save = async (): Promise<void> => {
    if (!name.trim()) return setError("要有名字");
    try {
      await onSave(name.trim());
    } catch (e) {
      setError(errorText(e));
    }
  };
  return (
    <Modal label={title} onClose={onClose} maxWidth="max-w-sm">
      <div className="p-5">
        <h2 className="mb-2 text-base font-bold">{title}</h2>
        {hint && <p className="mb-3 text-[13px] text-ink-dim">{hint}</p>}
        <input
          autoFocus
          value={name}
          onChange={(e) => setName(e.target.value)}
          onKeyDown={(e) => e.key === "Enter" && void save()}
          className="h-9 w-full rounded-md border border-border bg-control px-2.5 text-[13px] outline-none focus:border-accent"
        />
        {error && <p className="mt-2 text-[13px] text-accent-hover">{error}</p>}
        <div className="mt-4 flex justify-end gap-2">
          <button type="button" onClick={onClose} className="h-9 rounded-lg border border-border px-4 text-[13px] hover:bg-control">
            取消
          </button>
          <button type="button" onClick={() => void save()} className="h-9 rounded-lg bg-accent px-4 text-[13px] font-semibold text-white">
            保存
          </button>
        </div>
      </div>
    </Modal>
  );
}
