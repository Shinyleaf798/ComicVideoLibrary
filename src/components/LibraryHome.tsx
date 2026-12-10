import { useEffect, useRef, useState } from "react";
import { api, errorText, type ItemSummary, type Kind, type SortKey } from "../api";
import { useSetting } from "../settings";
import { MangaCard, VideoCard } from "./Cards";
import { ContinueSection, DEFAULT_HOME, RandomSection, type HomePrefs } from "./HomeSections";
import Pagination from "./Pagination";
import Segmented from "./Segmented";

const PAGE_SIZE = 60;
const SORTS: [SortKey, string][] = [
  ["added", "最新添加"],
  ["opened", "最常打开"],
  ["title", "标题"],
];

/** 每行几部的选项；0 = 自动（按窗口宽度排） */
const COLUMN_OPTIONS: Record<Kind, [number, string][]> = {
  manga: [[0, "自动"], [4, "4"], [5, "5"], [6, "6"], [7, "7"], [8, "8"]],
  video: [[0, "自动"], [2, "2"], [3, "3"], [4, "4"], [5, "5"]],
};

/**
 * 进详情页再回来时要回到原来的样子：第几页、捲到哪里。
 * 首页组件在进详情页时会被卸载，所以记在组件外面（漫画、视频各一份）；重开软件才清空。
 * 排序和每行几部记在设置里（重开软件也记得）。
 */
const pageMemory = new Map<Kind, number>();
const scrollMemory = new Map<Kind, number>();

/**
 * 漫画 / 视频首页：继续阅读 → 随机推荐 → 网格 + 排序 + 每行几部 + 分页（设计稿 Main.dc.html / VideoGrid.dc.html）。
 * `reloadKey` 变了就重新查（扫描进行中会定时变，网格边扫边长出来；关掉阅读器时也会变）。
 */
export default function LibraryHome(props: {
  kind: Kind;
  reloadKey: number;
  onOpen: (item: ItemSummary) => void;
  /** 「继续阅读」直接打开阅读器，不经过详情页 */
  onRead: (item: ItemSummary) => void;
  onAddDir: () => void;
}): React.JSX.Element {
  const { kind, reloadKey, onOpen, onRead, onAddDir } = props;
  const [home, setHome] = useSetting<HomePrefs>("home", DEFAULT_HOME);
  const sort = home.sort[kind] ?? "added";
  const columns = home.columns[kind] ?? 0;
  const [page, setPageState] = useState(() => pageMemory.get(kind) ?? 1);
  /** query = 这批资料是用什么条件查的：条件变了网格才淡入，扫描中刷新同一页不会一直闪 */
  const [data, setData] = useState<{ items: ItemSummary[]; total: number; query: string } | null>(null);
  const [error, setError] = useState<string | null>(null);
  /** 刚从详情页回来：资料载入后要捲回原来的位置 */
  const restoreScroll = useRef(scrollMemory.get(kind));

  const setPage = (n: number): void => {
    pageMemory.set(kind, n);
    setPageState(n);
  };

  // 切换漫画 / 视频：回到那一边上次看的那一页
  useEffect(() => {
    setPageState(pageMemory.get(kind) ?? 1);
  }, [kind]);

  useEffect(() => {
    let stale = false; // 快速连点时，晚回来的旧结果不要盖掉新的
    const query = `${kind}|${sort}|${page}`;
    api
      .listItems(kind, page, PAGE_SIZE, sort)
      .then((result) => {
        if (stale) return;
        // 页码超出范围（作品变少了、或记着的页码比现在的总页数大）：退到最后一页再查一次
        const last = Math.max(1, Math.ceil(result.total / PAGE_SIZE));
        if (page > last) {
          setPage(last);
          return;
        }
        setData({ ...result, query });
        setError(null);
        // 从详情页回来：等这一页画好再捲回去
        const y = restoreScroll.current;
        if (y != null) {
          restoreScroll.current = undefined;
          scrollMemory.delete(kind);
          requestAnimationFrame(() => window.scrollTo({ top: y }));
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

  // 打开作品前记下捲到哪里，回来时捲回去
  const open = (item: ItemSummary): void => {
    scrollMemory.set(kind, window.scrollY);
    onOpen(item);
  };

  // 换排序：留在同一页（第 2 页换成「最常打开」就看「最常打开」的第 2 页）
  const changeSort = (next: SortKey): void => {
    setHome({ sort: { ...home.sort, [kind]: next } });
  };

  const label = kind === "manga" ? "漫画" : "视频";
  const unit = kind === "manga" ? "本" : "部";
  const total = data?.total ?? 0;
  // 每行几部：自动 = 按窗口宽度能放几个就放几个；选了数字就固定
  const gridStyle = columns > 0 ? { gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))` } : undefined;
  const autoCols =
    kind === "manga" ? "grid-cols-[repeat(auto-fill,minmax(160px,1fr))]" : "grid-cols-[repeat(auto-fill,minmax(260px,1fr))]";

  return (
    <main className="mx-auto max-w-[1200px] px-10 pt-7 pb-10">
      {/* 继续阅读直接打开阅读器；继续观看打开视频页（会从上次的地方接着放） */}
      {page === 1 && <ContinueSection kind={kind} reloadKey={reloadKey} onRead={kind === "manga" ? onRead : open} />}
      {page === 1 && <RandomSection kind={kind} total={total} reloadKey={reloadKey} onOpen={open} />}

      <div className="mb-5 flex flex-wrap items-center justify-between gap-4">
        <h1 className="text-[22px] font-bold">
          {label}{" "}
          <span className="text-sm font-normal text-ink-dim">
            共 {total} {unit}
          </span>
        </h1>
        <div className="flex flex-wrap items-center gap-3">
          <Segmented label="排序" options={SORTS} value={sort} onChange={changeSort} />
          <div className="flex items-center gap-2">
            <span className="text-[13px] text-ink-dim">每行</span>
            <Segmented
              label="每行几部"
              options={COLUMN_OPTIONS[kind]}
              value={columns}
              onChange={(n) => setHome({ columns: { ...home.columns, [kind]: n } })}
            />
          </div>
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
      ) : (
        // key 换了 = 换了一批资料（换页、换排序）：整个网格重新淡入
        <div
          key={data?.query}
          style={gridStyle}
          className={`grid animate-fade-in ${columns > 0 ? "" : autoCols} ${kind === "manga" ? "gap-4" : "gap-x-4 gap-y-6"}`}
        >
          {data?.items.map((item) =>
            kind === "manga" ? (
              <MangaCard key={item.id} item={item} onOpen={() => open(item)} />
            ) : (
              <VideoCard key={item.id} item={item} onOpen={() => open(item)} />
            ),
          )}
        </div>
      )}

      <Pagination page={page} last={Math.ceil(total / PAGE_SIZE)} onPage={goPage} />
    </main>
  );
}
