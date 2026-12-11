import { useEffect, useRef, useState } from "react";
import { Check, CheckSquare, CloudOff } from "lucide-react";
import { api, errorText, type ItemSummary, type Kind, type SortKey } from "../api";
import { useSetting } from "../settings";
import { MangaCard, VideoCard } from "./Cards";
import { ContinueSection, DEFAULT_HOME, RandomSection, type HomePrefs } from "./HomeSections";
import Pagination from "./Pagination";
import BatchBar from "./BatchBar";
import Segmented from "./Segmented";

const PAGE_SIZE = 60;
const SORTS: [SortKey, string][] = [
  ["added", "最新添加"],
  ["opened", "最常打开"],
  ["title", "标题"],
];

/** 每行几部的选项；0 = 自动（按窗口宽度排） */
const COLUMN_OPTIONS: Record<Kind, [number, string][]> = {
  manga: [[0, "自动"], [5, "5"], [6, "6"], [7, "7"]],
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
  /** 历史记录里这一笔是第几页（没有 = 照上次看的那一页） */
  page?: number;
  /** 翻页：交给 App 记一笔历史 */
  onPage: (n: number, from: number) => void;
  reloadKey: number;
  onOpen: (item: ItemSummary) => void;
  /** 「继续阅读」直接打开阅读器，不经过详情页 */
  onRead: (item: ItemSummary) => void;
  onAddDir: () => void;
}): React.JSX.Element {
  const { kind, page: pageInHistory, onPage, reloadKey, onOpen, onRead, onAddDir } = props;
  const [home, setHome] = useSetting<HomePrefs>("home", DEFAULT_HOME);
  const sort = home.sort[kind] ?? "added";
  // 以前存的、现在已经没有的选项（例如漫画的 4、8）→ 换成最接近的
  const columns = nearestColumns(home.columns[kind] ?? 0, kind);
  const [page, setPageState] = useState(() => pageInHistory ?? pageMemory.get(kind) ?? 1);
  /** query = 这批资料是用什么条件查的：条件变了网格才淡入，扫描中刷新同一页不会一直闪 */
  const [data, setData] = useState<{ items: ItemSummary[]; total: number; query: string } | null>(null);
  const [error, setError] = useState<string | null>(null);
  // ---------- 多选编辑 ----------
  const [selecting, setSelecting] = useState(false);
  const [selected, setSelected] = useState<number[]>([]);
  /** 上一次点的是第几张（Shift 连选的起点） */
  const lastClicked = useRef<number | null>(null);
  const [batchMessage, setBatchMessage] = useState<string | null>(null);
  /** 批量做完要重新查一次（Ctrl+Z 的重新查由 App 的 reloadKey 负责） */
  const [localReload, setLocalReload] = useState(0);
  // ---------- 暂时的：只看还没抓到资料的（整批抓 nhentai 资料期间用，之后可以拿掉） ----------
  const [onlyUnfetched, setOnlyUnfetched] = useState(false);
  const [fetchReasons, setFetchReasons] = useState<Map<number, string>>(new Map());
  /** 刚从详情页回来：资料载入后要捲回原来的位置 */
  const restoreScroll = useRef(scrollMemory.get(kind));

  const setPage = (n: number): void => {
    pageMemory.set(kind, n);
    setPageState(n);
  };

  // 历史记录换到另一页（翻页、鼠标后退 / 前进）：跳到那一页，捲回离开时的位置
  useEffect(() => {
    if (pageInHistory == null) return;
    pageMemory.set(kind, pageInHistory);
    setPageState(pageInHistory);
    // 离开那一页时记下的位置；没记过（例如按「前进」）就从顶部开始
    restoreScroll.current = (window.history.state as { scrollY?: number } | null)?.scrollY ?? 0;
  }, [pageInHistory, kind]);

  // 切换漫画 / 视频：回到那一边上次看的那一页
  useEffect(() => {
    setPageState(pageMemory.get(kind) ?? 1);
  }, [kind]);

  useEffect(() => {
    let stale = false; // 快速连点时，晚回来的旧结果不要盖掉新的
    const query = `${kind}|${sort}|${page}|${onlyUnfetched}`;
    const request = onlyUnfetched
      ? api.filterItems({ kind, include: [], exclude: [], mode: "all", unfetched: true }, sort, page, PAGE_SIZE)
      : api.listItems(kind, page, PAGE_SIZE, sort);
    request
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
  }, [kind, page, sort, reloadKey, localReload, onlyUnfetched]);

  // 「还没抓到资料的」：每张卡片下面写原因
  useEffect(() => {
    if (!onlyUnfetched || !data) return setFetchReasons(new Map());
    api.fetchStatus(data.items.map((i) => i.id)).then(
      (list) =>
        setFetchReasons(
          new Map(list.map((s) => [s.itemId, s.noId ? "没有编号（先在详情页加来源）" : s.error ? `上次失败：${s.error}` : "还没抓"])),
        ),
      console.error,
    );
  }, [onlyUnfetched, data]);

  // 换到漫画 / 视频的另一边：多选清掉
  useEffect(() => {
    setSelecting(false);
    setSelected([]);
  }, [kind]);

  /** 点一张封面：多选模式下是勾选（按住 Shift 连选到上一次点的那张） */
  const pick = (index: number, shift: boolean): void => {
    const items = data?.items ?? [];
    const item = items[index];
    if (!item) return;
    if (shift && lastClicked.current != null) {
      const [from, to] = [Math.min(lastClicked.current, index), Math.max(lastClicked.current, index)];
      const range = items.slice(from, to + 1).map((i) => i.id);
      setSelected((old) => [...new Set([...old, ...range])]);
    } else {
      setSelected((old) => (old.includes(item.id) ? old.filter((x) => x !== item.id) : [...old, item.id]));
    }
    lastClicked.current = index;
  };

  /** 翻页：记一笔历史（App 会捲回顶部） */
  const goPage = (n: number): void => {
    if (n !== page) onPage(n, page);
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
      {page === 1 && !onlyUnfetched && (
        <ContinueSection kind={kind} reloadKey={reloadKey} onRead={kind === "manga" ? onRead : open} />
      )}
      {page === 1 && !onlyUnfetched && <RandomSection kind={kind} total={total} reloadKey={reloadKey} onOpen={open} />}

      <div className="mb-5 flex flex-wrap items-center justify-between gap-4">
        <h1 className="text-[22px] font-bold">
          {onlyUnfetched ? "还没抓到资料的" : label}{" "}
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
          {kind === "manga" && (
            <button
              type="button"
              onClick={() => {
                setOnlyUnfetched((on) => !on);
                setPage(1);
              }}
              aria-pressed={onlyUnfetched}
              title="暂时的：只看还没抓到 nhentai 资料的（没有编号、还没抓、上次失败）。可以在这里多选重抓"
              className={`flex h-9 items-center gap-1.5 rounded-lg border px-3 text-[13px] ${
                onlyUnfetched ? "border-marker bg-[#2a2314] text-marker" : "border-border hover:bg-control"
              }`}
            >
              <CloudOff className="size-3.5" aria-hidden="true" />
              还没抓到资料的
            </button>
          )}
          <button
            type="button"
            onClick={() => {
              setSelecting((on) => !on);
              setSelected([]);
              setBatchMessage(null);
            }}
            aria-pressed={selecting}
            className={`flex h-9 items-center gap-1.5 rounded-lg border px-3 text-[13px] ${
              selecting ? "border-accent bg-selected text-ink" : "border-border hover:bg-control"
            }`}
          >
            <CheckSquare className="size-3.5" aria-hidden="true" />
            多选编辑
          </button>
        </div>
      </div>

      {error && <p className="mb-4 rounded-lg bg-selected px-3 py-2 text-accent-hover">{error}</p>}
      {selecting && (
        <p className="mb-4 text-[13px] text-ink-dim">多选模式 · 点封面勾选，按住 Shift 可以连选</p>
      )}
      {batchMessage && <p className="mb-4 rounded-lg bg-[#16261b] px-3 py-2 text-[13px] text-online">{batchMessage}</p>}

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
          {data?.items.map((item, index) => {
            const card =
              kind === "manga" ? <MangaCard item={item} onOpen={() => open(item)} /> : <VideoCard item={item} onOpen={() => open(item)} />;
            // 外层一定要 flex-col：卡片是按钮，按钮只有在 flex / grid 里才会被撑满宽度，
            // 包在普通 div 里会缩成内容的宽度（漫画卡片的内容全是叠上去的，会缩到看不见）
            const reason = onlyUnfetched ? fetchReasons.get(item.id) : undefined;
            const reasonLine = reason && (
              <span className="mt-1 truncate text-[11px] text-marker" title={reason}>
                {reason}
              </span>
            );
            if (!selecting)
              return (
                <div key={item.id} className="flex min-w-0 flex-col">
                  {card}
                  {reasonLine}
                </div>
              );
            const on = selected.includes(item.id);
            // 多选模式：卡片上盖一层透明按钮，点了是勾选，不会打开作品
            return (
              <div key={item.id} className={`relative flex min-w-0 flex-col rounded-md ${on ? "outline-3 outline-offset-2 outline-accent" : ""}`}>
                {card}
                <button
                  type="button"
                  onClick={(e) => pick(index, e.shiftKey)}
                  aria-pressed={on}
                  aria-label={`选择 ${item.title}`}
                  className={`absolute inset-0 z-10 rounded-md ${on ? "bg-accent/15" : "hover:bg-white/5"}`}
                >
                  <span
                    className={`absolute top-2 left-2 flex size-6 items-center justify-center rounded-md border-2 ${
                      on ? "border-accent bg-accent" : "border-white/70 bg-black/40"
                    }`}
                  >
                    {on && <Check className="size-4 text-white" aria-hidden="true" />}
                  </span>
                </button>
                {reasonLine}
              </div>
            );
          })}
        </div>
      )}

      <Pagination page={page} last={Math.ceil(total / PAGE_SIZE)} onPage={goPage} />

      {selecting && (
        <BatchBar
          kind={kind}
          selected={selected}
          onSelectPage={() => setSelected((old) => [...new Set([...old, ...(data?.items ?? []).map((i) => i.id)])])}
          onClear={() => setSelected([])}
          onExit={() => {
            setSelecting(false);
            setSelected([]);
          }}
          onDone={(message) => {
            setBatchMessage(message);
            setLocalReload((n) => n + 1);
          }}
        />
      )}
    </main>
  );
}

/** 存的每行几部不在选项里时，换成最接近的那个（0 = 自动照旧） */
function nearestColumns(n: number, kind: Kind): number {
  if (n <= 0) return 0;
  const choices = COLUMN_OPTIONS[kind].map(([v]) => v).filter((v) => v > 0);
  return choices.reduce((best, v) => (Math.abs(v - n) < Math.abs(best - n) ? v : best), choices[0] ?? 0);
}
