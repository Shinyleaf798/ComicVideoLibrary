import { useEffect, useState } from "react";
import { ArrowLeft, BookOpen, ChevronDown, FolderOpen, Star } from "lucide-react";
import { api, errorText, media, type FilterQuery, type ItemDetail, type ItemSummary, type SourceInfo } from "../api";
import { formatDate, formatSize } from "../format";
import AddToCollection from "./AddToCollection";
import FetchDialog from "./FetchDialog";
import SourcesSection from "./SourcesSection";
import ItemNames from "./ItemNames";

/** 「全部页面」一开始先显示几页；页数多的漫画点「显示全部」才全部列出 */
const FIRST_PAGES = 40;

/**
 * 漫画详情页（设计稿 MangaDetail.dc.html）。
 * M2 先做：封面、标题、评分、文件信息、阅读按钮、全部页面缩略图。
 * 四语言名称和标签（M4）、来源（M6）、收藏夹（M5）先放占位，按钮点不了。
 */
export default function MangaDetail(props: {
  id: number;
  reloadKey: number;
  /** 返回上一页（可能是首页，也可能是别的作品） */
  onBack: () => void;
  /** 面包屑的「漫画」：回漫画首页 */
  onHome: () => void;
  onRead: (page: number) => void;
  /** 选了几个标签后「同时搜索这 N 个条件」 */
  onFilter: (query: FilterQuery) => void;
  /** 打开另一部作品（来源重复时的连结） */
  onOpen: (item: ItemSummary) => void;
}): React.JSX.Element {
  const { id, reloadKey, onBack, onHome, onRead, onFilter, onOpen } = props;
  const [sources, setSources] = useState<SourceInfo[]>([]);
  const [fetching, setFetching] = useState(false);
  const [fetchNote, setFetchNote] = useState<string | null>(null);
  const hasNhentai = sources.some((s) => s.site === "nhentai");
  /** 标题改了：重新查一次作品（大标题跟着变） */
  const [titleVersion, setTitleVersion] = useState(0);
  const [addingToCollection, setAddingToCollection] = useState(false);
  const [item, setItem] = useState<ItemDetail | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [showAll, setShowAll] = useState(false);
  /** 资料框展开了没（平常收起） */
  const [infoOpen, setInfoOpen] = useState(false);

  // reloadKey：从阅读器回来时重新查，阅读进度才会更新
  useEffect(() => {
    api.getItem(id).then(setItem, (e: unknown) => setError(errorText(e)));
  }, [id, reloadKey, titleVersion]);

  if (!item) {
    return <main className="mx-auto max-w-[1200px] px-10 py-7 text-ink-dim">{error ?? "载入中…"}</main>;
  }

  const total = item.pageCount ?? 0;
  const readPage = item.readPage ?? 0;
  const canContinue = readPage > 1 && readPage < total;
  const shownPages = showAll ? total : Math.min(total, FIRST_PAGES);
  const offlineText = item.missing ? "上次扫描时找不到这个文件（搬走或删掉了）" : `请接上「${item.volumeLabel}」才能阅读`;

  const rate = (n: number): void => {
    // 再点一次同一颗星 = 清除评分
    const next = item.rating === n ? null : n;
    setItem({ ...item, rating: next });
    api.setRating(item.id, next).catch((e: unknown) => setError(errorText(e)));
  };

  const info: [string, React.ReactNode][] = [
    ["页数", total],
    ["格式", `${item.format === "folder" ? "图片文件夹" : item.format.toUpperCase()} · ${formatSize(item.size)}`],
    ["添加于", formatDate(item.addedAt).slice(0, 10)],
    ["阅读进度", readPage > 0 ? `第 ${readPage} / ${total} 页` : "还没读过"],
    ["上次阅读", item.lastOpenedAt ? formatDate(item.lastOpenedAt).slice(0, 16) : "—"],
    ["打开次数", item.openCount],
  ];

  return (
    <main className="mx-auto max-w-[1200px] px-10 pt-5 pb-10">
      <nav className="mb-5 flex items-center gap-3 text-[13px] text-ink-dim">
        <button type="button" onClick={onBack} className="flex items-center gap-1 hover:text-ink" title="返回上一页（鼠标侧键 / Alt + ← 也可以）">
          <ArrowLeft className="size-4" aria-hidden="true" />
          返回
        </button>
        <span className="text-border">|</span>
        <span>
          <button type="button" onClick={onHome} className="text-accent hover:text-accent-hover">
            漫画
          </button>{" "}
          / <span className="text-ink">{item.title}</span>
        </span>
      </nav>

      <div className="flex gap-8">
        {/* 封面：用第 1 页的原图（比缩略图清楚）；硬盘没接上时退回本机的缩略图 */}
        {/* 照图片本身的比例（像 nhentai），self-start：不要被右边的资料拉高、上下留空 */}
        <div className="w-[300px] shrink-0 self-start overflow-hidden rounded-lg">
          {item.online ? (
            <img src={media.page(item.id, 1)} alt="封面" className="block h-auto max-h-[640px] w-full object-contain" />
          ) : item.hasThumb ? (
            <img src={media.thumb(item.id)} alt="封面" className="block h-auto max-h-[640px] w-full object-contain opacity-70" />
          ) : (
            <div className="relative aspect-[1/1.414] bg-control">
              <BookOpen className="absolute top-1/2 left-1/2 size-16 -translate-1/2 text-white/20" aria-hidden="true" />
            </div>
          )}
        </div>

        <div className="flex min-w-0 flex-1 flex-col gap-5">
          <div className="flex flex-col gap-2">
            <h1 className="text-[26px] leading-tight font-bold break-words">{item.title}</h1>
            {/* 四语言名称（日 / 罗 / 英）在 M4 加；现在先显示文件名 */}
            <div className="text-xs break-all text-ink-dim">{item.path.split(/[\\/]/).pop()}</div>
            <div className="mt-1 flex items-center gap-1 text-[13px] text-ink-dim">
              <span className="mr-1.5">我的评分</span>
              {[1, 2, 3, 4, 5].map((n) => (
                <button
                  key={n}
                  type="button"
                  onClick={() => rate(n)}
                  aria-label={`评 ${n} 星`}
                  title={item.rating === n ? "再点一次清除评分" : `${n} 星`}
                  className="p-0.5"
                >
                  <Star
                    className={`size-5 ${item.rating && n <= item.rating ? "fill-marker text-marker" : "text-border"}`}
                    aria-hidden="true"
                  />
                </button>
              ))}
              <span className="ml-1.5">{item.rating ? `${item.rating} 星` : "未评分"}</span>
            </div>
          </div>

          <ItemNames
            itemId={item.id}
            kind="manga"
            onFilter={onFilter}
            onTitlesChanged={() => setTitleVersion((v) => v + 1)}
            version={titleVersion}
          />

          {/* 资料框：平常收起，只显示前 4 项；展开才有上次阅读、打开次数、位置、来源。
              展开 / 收起用 grid-template-rows 0fr ↔ 1fr 做高度动画（不用量高度） */}
          <div className="relative rounded-lg border border-control bg-panel px-4 py-3.5 pr-24 text-[13px]">
            <button
              type="button"
              onClick={() => setInfoOpen((v) => !v)}
              aria-expanded={infoOpen}
              className="absolute top-3 right-3 flex items-center gap-1 rounded-md px-2 py-1 text-xs text-ink-dim hover:bg-control hover:text-ink"
            >
              {infoOpen ? "收起" : "更多"}
              <ChevronDown className={`size-3.5 transition-transform duration-300 ${infoOpen ? "rotate-180" : ""}`} aria-hidden="true" />
            </button>
            <div className="grid grid-cols-4 gap-3">
              {info.slice(0, 4).map(([label, value]) => (
                <InfoCell key={label} label={label} value={value} />
              ))}
            </div>
            <div
              className={`grid transition-[grid-template-rows,opacity] duration-300 ease-out ${
                infoOpen ? "grid-rows-[1fr] opacity-100" : "grid-rows-[0fr] opacity-0"
              }`}
              // 收起时里面的按钮不要被 Tab 选到
              inert={!infoOpen}
            >
              {/* 收起时也留着（按编号抓取资料要用到来源），只是高度是 0 */}
              <div className="min-h-0 overflow-hidden">
                <div className="grid grid-cols-4 gap-3 pt-3">
                  {info.slice(4).map(([label, value]) => (
                    <InfoCell key={label} label={label} value={value} />
                  ))}
                  <div className="col-span-full">
                    <div className="text-xs text-ink-dim">位置</div>
                    <div className="mt-0.5 break-all">
                      {item.location}
                      {!item.online && <span className="ml-2 text-marker">（{item.missing ? "找不到文件" : "离线"}）</span>}
                    </div>
                  </div>
                  <SourcesSection itemId={item.id} onChange={setSources} onOpen={onOpen} />
                </div>
              </div>
            </div>
          </div>

          <div className="flex flex-wrap gap-2.5">
            {canContinue && (
              <button
                type="button"
                disabled={!item.online}
                onClick={() => onRead(readPage)}
                className="h-11 rounded-lg bg-accent px-5 font-semibold text-white enabled:hover:brightness-110 disabled:opacity-40"
              >
                从第 {readPage} 页继续
              </button>
            )}
            <button
              type="button"
              disabled={!item.online}
              onClick={() => onRead(1)}
              className={`h-11 rounded-lg px-[18px] disabled:opacity-40 ${
                canContinue
                  ? "border border-border bg-control enabled:hover:bg-border"
                  : "bg-accent font-semibold text-white enabled:hover:brightness-110"
              }`}
            >
              从头阅读
            </button>
            <button
              type="button"
              onClick={() => setAddingToCollection(true)}
              className="h-11 rounded-lg border border-border px-[18px] hover:bg-control"
            >
              ＋ 加入收藏夹
            </button>
            <button
              type="button"
              disabled={!hasNhentai}
              onClick={() => setFetching(true)}
              title={hasNhentai ? "从 nhentai 抓标题、作者、作品、角色、标签" : "先在「来源」加 nhentai 编号"}
              className="h-11 rounded-lg border border-border px-[18px] enabled:hover:bg-control disabled:opacity-40"
            >
              按编号抓取资料
            </button>
            <button
              type="button"
              disabled={!item.online}
              onClick={() => api.showInFolder(item.id).catch((e: unknown) => setError(errorText(e)))}
              className="flex h-11 items-center gap-2 rounded-lg border border-border px-[18px] enabled:hover:bg-control disabled:opacity-40"
            >
              <FolderOpen className="size-4" aria-hidden="true" />
              在资源管理器中显示
            </button>
          </div>
          {!item.online && <p className="text-[13px] text-marker">{offlineText}</p>}
          {fetchNote && <p className="rounded-lg bg-[#16261b] px-3 py-2 text-[13px] text-online">{fetchNote}</p>}
          {error && <p className="rounded-lg bg-selected px-3 py-2 text-accent-hover">{error}</p>}
        </div>
      </div>

      <h2 className="mt-9 mb-3.5 text-lg font-bold">
        全部页面 <span className="text-[13px] font-normal text-ink-dim">{total} 页 · 缩略图第一次打开时生成</span>
      </h2>
      <div className="grid grid-cols-[repeat(auto-fill,minmax(120px,1fr))] gap-3">
        {Array.from({ length: shownPages }, (_, i) => i + 1).map((n) => (
          <button
            key={n}
            type="button"
            disabled={!item.online}
            onClick={() => onRead(n)}
            className="flex flex-col gap-1.5 text-center text-xs text-ink-dim enabled:hover:text-ink"
          >
            <span
              className={`relative block aspect-[1/1.414] overflow-hidden rounded bg-control ${
                n === readPage ? "outline-2 outline-offset-2 outline-accent" : ""
              }`}
            >
              {item.online && (
                <img
                  src={media.pageThumb(item.id, n)}
                  alt=""
                  loading="lazy"
                  className="absolute inset-0 size-full object-contain"
                  // 生成失败（例如格式不支持）就只留页码
                  onError={(e) => (e.currentTarget.style.display = "none")}
                />
              )}
            </span>
            {n}
          </button>
        ))}
      </div>
      {shownPages < total && (
        <div className="mt-5 flex justify-center">
          <button
            type="button"
            onClick={() => setShowAll(true)}
            className="h-10 rounded-lg border border-border bg-control px-5 hover:bg-border"
          >
            显示全部 {total} 页
          </button>
        </div>
      )}
      {addingToCollection && <AddToCollection itemId={item.id} kind="manga" onClose={() => setAddingToCollection(false)} />}
      {fetching && (
        <FetchDialog
          itemId={item.id}
          onClose={() => setFetching(false)}
          onApplied={(changed) => {
            setFetching(false);
            setFetchNote(`从 nhentai 写进了 ${changed} 处`);
            setTitleVersion((v) => v + 1);
          }}
        />
      )}
    </main>
  );
}

/** 资料框的一格：小字标题 + 内容 */
function InfoCell(props: { label: string; value: React.ReactNode }): React.JSX.Element {
  return (
    <div>
      <div className="text-xs text-ink-dim">{props.label}</div>
      <div className="mt-0.5">{props.value}</div>
    </div>
  );
}
