import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ChevronLeft, Settings2, ZoomIn, ZoomOut } from "lucide-react";
import { api, errorText, media, type Direction, type ItemDetail } from "../api";
import { ALL_ACTIONS, SCOPE_OF, actionFor, keyLabel, keyName, typingIn, useKeyMap, type ActionId } from "../keys";
import { useSetting } from "../settings";
import Segmented from "./Segmented";

/**
 * 漫画阅读器（设计稿 Reader.dc.html）。
 *
 * - 单页 / 双页 / 条漫；左→右（默认）/ 右→左（日漫）；适合高度 / 适合宽度 / 原始大小
 * - 放大：在缩放方式的基础上再放大（1.0× 起，不会比原本小）
 * - 翻页：点画面左半边 / 右半边、快捷键（设置页可改）、底部 ‹ › 和进度条
 * - 顶栏和底栏平常藏起来：鼠标移到画面最上面 / 最下面，或按右键，才显示
 * - 顶栏的齿轮打开简易设置；完整的设置（改快捷键）在顶部的「设置」页
 * - 进度自动保存
 *
 * 模式、缩放、倍率、预载、点击翻页、默认方向是全局设置（后端 setting 表的 `reader`）；
 * 在阅读器里切换过方向的漫画会各自记住，没切换过的跟着默认方向（左→右）。
 */

export type Mode = "single" | "double" | "strip";
export type Fit = "height" | "width" | "orig";
/** 点画面翻页：点左半边 / 右半边翻页（跟着阅读方向），或关闭 */
export type ClickZones = "halves" | "off";

export interface ReaderPrefs {
  mode: Mode;
  fit: Fit;
  zoom: number;
  /** 预载接下来几页 */
  preload: number;
  clickZones: ClickZones;
  /** 捲动快捷键一次捲多少（画面高度的几成） */
  scrollStep: number;
  /** 没单独设过方向的漫画用哪个方向 */
  defaultDirection: Direction;
  /** 鼠标离开工具栏后，过几秒才收起 */
  hideDelay: number;
}

export const DEFAULT_READER: ReaderPrefs = {
  mode: "single",
  fit: "height",
  zoom: 1,
  preload: 2,
  clickZones: "halves",
  scrollStep: 0.6,
  defaultDirection: "ltr",
  hideDelay: 2.5,
};

/** 工具栏收起延迟的选项（秒）；0 = 一离开就收起 */
export const HIDE_DELAYS = [0, 1, 2, 2.5, 3, 5, 10];

/** 设置面板和设置页上显示的样子 */
export function hideDelayLabel(seconds: number): string {
  return seconds === 0 ? "无（一离开就收起）" : `${seconds} 秒`;
}

/**
 * 读设置时整理一下：旧版存过的值（例如以前的点击区域 "sides"）换成现在有的，倍率不小于 1。
 * 读阅读器设置一律经过这里：`const prefs = useReaderPrefs()`
 */
export function useReaderPrefs(): [ReaderPrefs, (patch: Partial<ReaderPrefs>) => void] {
  const [raw, setPrefs] = useSetting<ReaderPrefs>("reader", DEFAULT_READER);
  const prefs: ReaderPrefs = {
    ...raw,
    clickZones: raw.clickZones === "off" ? "off" : "halves",
    defaultDirection: raw.defaultDirection === "rtl" ? "rtl" : "ltr",
    zoom: Math.max(1, Number(raw.zoom) || 1),
    hideDelay: Number.isFinite(Number(raw.hideDelay)) ? Math.min(30, Math.max(0, Number(raw.hideDelay))) : DEFAULT_READER.hideDelay,
  };
  return [prefs, setPrefs];
}

export const MODES: [Mode, string][] = [
  ["single", "单页"],
  ["double", "双页"],
  ["strip", "条漫"],
];
export const DIRS: [Direction, string][] = [
  ["ltr", "左→右"],
  ["rtl", "右→左（日漫）"],
];
export const FITS: [Fit, string][] = [
  ["height", "适合高度"],
  ["width", "适合宽度"],
  ["orig", "原始大小"],
];

/** 放大的档位。最小 1.0×：「缩小」最多回到缩放方式本来的大小 */
const ZOOMS = [1, 1.25, 1.5, 1.75, 2, 2.5, 3, 4];

/** 翻页后停多久才存进度（连续翻页时不用每一页都存） */
const SAVE_DELAY_MS = 800;

/** 鼠标离画面上下边缘多近时显示工具栏（像素） */
const BAR_EDGE = 80;

/** 条漫在「适合高度」时的阅读宽度（条漫没有「高度」可言，就当成舒服的阅读宽度） */
const STRIP_WIDTH = 900;

// ---------- 双页的页码规则 ----------
// 第 1 页是封面，单独一页；之后两页一组：(2,3)、(4,5)……
// 「一组」用它的第一页代表。

function spreadStart(page: number): number {
  return page <= 1 ? 1 : page % 2 === 0 ? page : page - 1;
}

/** 现在画面上的页码（依阅读顺序，还没按方向左右对调） */
function shownPages(mode: Mode, page: number, total: number): number[] {
  if (mode !== "double") return [page];
  const s = spreadStart(page);
  return s === 1 || s >= total ? [s] : [s, s + 1];
}

function nextPage(mode: Mode, page: number, total: number): number {
  if (mode !== "double") return Math.min(total, page + 1);
  const s = spreadStart(page);
  return Math.min(total, s === 1 ? 2 : s + 2);
}

function prevPage(mode: Mode, page: number): number {
  if (mode !== "double") return Math.max(1, page - 1);
  const s = spreadStart(page);
  return s <= 2 ? 1 : s - 2;
}

function stepZoom(zoom: number, delta: 1 | -1): number {
  const index = ZOOMS.findIndex((z) => z >= zoom - 0.001);
  const at = index === -1 ? ZOOMS.length - 1 : index;
  return ZOOMS[Math.min(ZOOMS.length - 1, Math.max(0, at + delta))] ?? 1;
}

/** 量一个元素现在的宽高（窗口一变就更新） */
function useSize(ref: React.RefObject<HTMLElement | null>): { width: number; height: number } {
  const [size, setSize] = useState({ width: 0, height: 0 });
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const observer = new ResizeObserver(() => setSize({ width: el.clientWidth, height: el.clientHeight }));
    observer.observe(el);
    return () => observer.disconnect();
  }, [ref]);
  return size;
}

export default function MangaReader(props: { id: number; startPage: number; onClose: () => void }): React.JSX.Element {
  const { id, startPage, onClose } = props;
  const [item, setItem] = useState<ItemDetail | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [prefs, setPrefs] = useReaderPrefs();
  const [keyMap] = useKeyMap();
  /** 这部漫画自己的方向；null = 没设过，跟着默认方向 */
  const [itemDir, setItemDir] = useState<Direction | null>(null);
  const dir = itemDir ?? prefs.defaultDirection;
  /** 工具栏：鼠标靠近上下边缘 / 右键钉住 / 设置面板开着，三者任一就显示 */
  const [barsHover, setBarsHover] = useState(false);
  const [barsPinned, setBarsPinned] = useState(false);
  const [panelOpen, setPanelOpen] = useState(false);
  const barsVisible = barsHover || barsPinned || panelOpen;
  const topBarRef = useRef<HTMLDivElement>(null);
  const bottomBarRef = useRef<HTMLDivElement>(null);
  const [page, setPage] = useState(Math.max(1, startPage));
  const stageRef = useRef<HTMLDivElement>(null);
  const stripRef = useRef<HTMLDivElement>(null);
  const { mode, fit } = prefs;
  const zoom = prefs.zoom;
  const total = item?.pageCount ?? 0;

  useEffect(() => {
    api.getItem(id).then(
      (detail) => {
        setItem(detail);
        setItemDir(detail.direction);
      },
      (e: unknown) => setError(errorText(e)),
    );
    void api.markOpened(id);
  }, [id]);

  // 阅读器盖在详情页上面：打开时锁住后面那一页的滚动，不然滚轮滚到底会带着后面一起滚
  useEffect(() => {
    const html = document.documentElement;
    const before = html.style.overflow;
    html.style.overflow = "hidden";
    return () => {
      html.style.overflow = before;
    };
  }, []);

  const shown = useMemo(() => shownPages(mode, page, total), [mode, page, total]);
  // 「读到第几页」= 画面上最后一页
  const reached = shown[shown.length - 1] ?? page;

  const forward = useCallback(() => setPage((p) => nextPage(mode, p, total)), [mode, total]);
  const back = useCallback(() => setPage((p) => prevPage(mode, p)), [mode]);
  // 右→左时，「下一页」在左边
  const nextOnLeft = dir === "rtl";
  const leftAction = nextOnLeft ? forward : back;
  const rightAction = nextOnLeft ? back : forward;

  const setZoom = useCallback((z: number) => setPrefs({ zoom: z }), [setPrefs]);
  const zoomBy = useCallback((delta: 1 | -1) => setZoom(stepZoom(zoom, delta)), [zoom, setZoom]);

  // ---------- 自动保存进度 ----------
  const pending = useRef<number | null>(null);
  useEffect(() => {
    if (!item) return;
    pending.current = reached;
    const timer = window.setTimeout(() => {
      void api.saveReadProgress(id, reached);
      pending.current = null;
    }, SAVE_DELAY_MS);
    return () => window.clearTimeout(timer);
  }, [id, item, reached]);
  // 关掉阅读器时，还没存的那一页马上存
  useEffect(
    () => () => {
      if (pending.current != null) void api.saveReadProgress(id, pending.current);
    },
    [id],
  );

  // ---------- 换页时回到开头、预载接下来几页 ----------
  useEffect(() => {
    const stage = stageRef.current;
    // 右→左阅读从右上角开始看，左→右从左上角
    if (mode !== "strip" && stage) stage.scrollTo({ top: 0, left: dir === "rtl" ? stage.scrollWidth : 0 });
    if (!item || mode === "strip") return;
    let p = page;
    for (let i = 0; i < prefs.preload; i++) {
      const next = nextPage(mode, p, total);
      if (next === p) break;
      for (const n of shownPages(mode, next, total)) new Image().src = media.page(item.id, n);
      p = next;
    }
  }, [item, mode, page, total, dir, prefs.preload]);

  // ---------- 全屏（只用快捷键，顶栏没有按钮） ----------
  const toggleFullscreen = useCallback(() => {
    if (document.fullscreenElement) void document.exitFullscreen();
    else void document.documentElement.requestFullscreen();
  }, []);
  // 关掉阅读器时如果还在全屏，一起退出
  useEffect(() => {
    return () => {
      if (document.fullscreenElement) void document.exitFullscreen();
    };
  }, []);

  // ---------- 快捷键（设置页可以改） ----------
  const scrollBy = useCallback(
    (direction: 1 | -1) => {
      const el = mode === "strip" ? stripRef.current : stageRef.current;
      if (el) el.scrollBy({ top: direction * el.clientHeight * prefs.scrollStep, behavior: "smooth" });
    },
    [mode, prefs.scrollStep],
  );
  useEffect(() => {
    const handlers: Partial<Record<ActionId, () => void>> = {
      pageLeft: leftAction,
      pageRight: rightAction,
      pageNext: forward,
      pagePrev: back,
      scrollUp: () => scrollBy(-1),
      scrollDown: () => scrollBy(1),
      zoomIn: () => zoomBy(1),
      zoomOut: () => zoomBy(-1),
      fullscreen: toggleFullscreen,
      close: () => {
        // 设置面板开着就先关面板；全屏时由浏览器负责退出全屏，不关阅读器
        if (panelOpen) setPanelOpen(false);
        else if (!document.fullscreenElement) onClose();
      },
    };
    const onKey = (event: KeyboardEvent): void => {
      if (typingIn(event.target)) return;
      const name = keyName(event);
      const action = name ? actionFor(keyMap, name, "reader") : null;
      if (!action) return;
      event.preventDefault();
      handlers[action]?.();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [keyMap, leftAction, rightAction, forward, back, scrollBy, zoomBy, toggleFullscreen, onClose, panelOpen]);

  const changeDir = (next: Direction): void => {
    setItemDir(next);
    api.setMangaDirection(id, next).catch((e: unknown) => setError(errorText(e)));
  };

  // 点画面翻页：点在画面左半边还是右半边（不在图上盖透明按钮，免得挡住滚轮）
  const onStageClick = (event: React.MouseEvent<HTMLDivElement>): void => {
    if (panelOpen) {
      setPanelOpen(false); // 设置面板开着时，点画面只是关掉面板
      return;
    }
    if (prefs.clickZones === "off") return;
    const rect = event.currentTarget.getBoundingClientRect();
    if (event.clientX - rect.left < rect.width / 2) leftAction();
    else rightAction();
  };

  // ---------- 工具栏：靠近上下边缘马上显示，离开后过 hideDelay 秒才收起 ----------
  const hideTimer = useRef<number | null>(null);
  const showBars = (): void => {
    if (hideTimer.current != null) {
      window.clearTimeout(hideTimer.current);
      hideTimer.current = null;
    }
    setBarsHover(true);
  };
  const hideBarsLater = (): void => {
    if (!barsHover || hideTimer.current != null) return; // 已经收起、或已经在倒数
    if (prefs.hideDelay === 0) {
      setBarsHover(false); // 设成「无」：一离开就收起
      return;
    }
    hideTimer.current = window.setTimeout(() => {
      hideTimer.current = null;
      setBarsHover(false);
    }, prefs.hideDelay * 1000);
  };
  useEffect(
    () => () => {
      if (hideTimer.current != null) window.clearTimeout(hideTimer.current);
    },
    [],
  );

  // 鼠标在不在上下边缘（工具栏本身比较高时，以工具栏的高度为准）
  const onMouseMove = (event: React.MouseEvent<HTMLDivElement>): void => {
    const rect = event.currentTarget.getBoundingClientRect();
    const y = event.clientY - rect.top;
    const top = Math.max(BAR_EDGE, topBarRef.current?.offsetHeight ?? 0);
    const bottom = Math.max(BAR_EDGE, bottomBarRef.current?.offsetHeight ?? 0);
    if (y <= top || y >= rect.height - bottom) showBars();
    else hideBarsLater();
  };

  const unavailable = error ?? (item && !item.online ? (item.missing ? "上次扫描时找不到这个文件" : `请接上「${item.volumeLabel}」`) : null);
  const pageText = shown.length > 1 ? `${shown[0]}–${shown[1]}` : String(reached);
  const keysOf = (action: ActionId): string => (keyMap[action] ?? []).map(keyLabel).join(" / ");

  return (
    <div
      className="fixed inset-0 z-40 overflow-hidden bg-topbar"
      role="dialog"
      aria-label="漫画阅读器"
      onMouseMove={onMouseMove}
      onMouseLeave={hideBarsLater}
      // 右键：钉住 / 收起工具栏（不弹出浏览器的右键菜单）
      onContextMenu={(event) => {
        event.preventDefault();
        setBarsPinned((pinned) => !pinned);
      }}
    >
      {/* ---------- 顶栏（平常藏起来，盖在画面上面） ---------- */}
      <div
        ref={topBarRef}
        className={`absolute inset-x-0 top-0 z-10 flex flex-wrap items-center gap-3 border-b border-black bg-topbar/95 px-3 py-2 transition duration-200 ${
          barsVisible ? "" : "pointer-events-none -translate-y-full opacity-0"
        }`}
      >
        <button
          type="button"
          onClick={onClose}
          aria-label="关闭阅读器"
          title={`关闭（${keysOf("close")}）`}
          className="flex size-10 items-center justify-center rounded-lg hover:bg-control"
        >
          <ChevronLeft className="size-5" aria-hidden="true" />
        </button>
        <div className="min-w-0 flex-1">
          <div className="truncate text-sm font-semibold">{item?.title}</div>
          <div className="text-xs text-ink-dim tabular-nums">
            第 {pageText} / {total || "…"} 页
          </div>
        </div>
        <Segmented size="sm" label="阅读模式" options={MODES} value={mode} onChange={(m) => setPrefs({ mode: m })} />
        <Segmented size="sm" label="阅读方向" options={DIRS} value={dir} onChange={changeDir} />
        <Segmented size="sm" label="缩放方式" options={FITS} value={fit} onChange={(f) => setPrefs({ fit: f })} />
        {/* 放大 / 缩小：最小 1.0×（缩放方式本来的大小） */}
        <div className="flex items-center gap-0.5 rounded-lg bg-control p-[3px] text-xs">
          <button
            type="button"
            onClick={() => zoomBy(-1)}
            disabled={zoom <= 1}
            aria-label="缩小"
            title={`缩小（${keysOf("zoomOut")}）`}
            className="rounded-md p-1.5 text-ink-dim enabled:hover:text-ink disabled:opacity-30"
          >
            <ZoomOut className="size-4" aria-hidden="true" />
          </button>
          <button
            type="button"
            onClick={() => setZoom(1)}
            title="回到 1.0×"
            className="w-11 rounded-md py-1.5 text-center tabular-nums hover:bg-border"
          >
            {zoom % 1 === 0 ? zoom.toFixed(1) : String(zoom)}×
          </button>
          <button
            type="button"
            onClick={() => zoomBy(1)}
            disabled={zoom >= (ZOOMS[ZOOMS.length - 1] ?? 4)}
            aria-label="放大"
            title={`放大（${keysOf("zoomIn")}）`}
            className="rounded-md p-1.5 text-ink-dim enabled:hover:text-ink disabled:opacity-30"
          >
            <ZoomIn className="size-4" aria-hidden="true" />
          </button>
        </div>
        <button
          type="button"
          onClick={() => setPanelOpen((open) => !open)}
          aria-label="阅读器设置"
          aria-expanded={panelOpen}
          title="阅读器设置"
          className={`flex size-10 items-center justify-center rounded-lg hover:bg-control ${panelOpen ? "bg-control" : ""}`}
        >
          <Settings2 className="size-[18px]" aria-hidden="true" />
        </button>
        {panelOpen && (
          <ReaderSettingsPanel prefs={prefs} setPrefs={setPrefs} keysOf={keysOf} onClose={() => setPanelOpen(false)} />
        )}
      </div>

      {/* ---------- 画面（占满整个窗口） ---------- */}
      <div className="absolute inset-0 flex flex-col">
      {unavailable ? (
        <p className="flex-1 p-10 text-center text-marker">{unavailable}</p>
      ) : !item ? (
        <p className="flex-1 p-10 text-center text-ink-dim">载入中…</p>
      ) : mode === "strip" ? (
        <StripView scrollRef={stripRef} item={item} total={total} fit={fit} zoom={zoom} startPage={page} onPage={setPage} />
      ) : (
        <PagedView
          stageRef={stageRef}
          itemId={item.id}
          pages={shown}
          dir={dir}
          fit={fit}
          zoom={zoom}
          clickable={prefs.clickZones !== "off"}
          onClick={onStageClick}
        />
      )}
      </div>

      {/* ---------- 页数：工具栏收起时显示在左上角，打开时藏起来（顶栏里已经有） ---------- */}
      {item && !unavailable && (
        <div
          aria-hidden={barsVisible}
          className={`pointer-events-none absolute top-3 left-3 z-10 rounded-md bg-black/60 px-2.5 py-1 text-xs text-ink tabular-nums transition-opacity duration-200 ${
            barsVisible ? "opacity-0" : "opacity-100"
          }`}
        >
          第 {pageText} / {total} 页
        </div>
      )}

      {/* ---------- 底栏：‹ 进度条 ›（平常藏起来） ---------- */}
      <div
        ref={bottomBarRef}
        className={`absolute inset-x-0 bottom-0 z-10 flex items-center gap-3 border-t border-black bg-topbar/95 px-4 py-2.5 transition duration-200 ${
          barsVisible ? "" : "pointer-events-none translate-y-full opacity-0"
        }`}
      >
        <button
          type="button"
          onClick={leftAction}
          aria-label={nextOnLeft ? "下一页" : "上一页"}
          className="size-10 rounded-lg bg-control text-lg hover:bg-border"
        >
          ‹
        </button>
        {/* 右→左时进度条也反过来：从右往左长 */}
        <input
          type="range"
          min={1}
          max={Math.max(1, total)}
          value={reached}
          dir={dir === "rtl" ? "rtl" : "ltr"}
          onChange={(e) => setPage(Number(e.target.value))}
          aria-label="跳到第几页"
          className="h-1 min-w-0 flex-1 cursor-pointer accent-accent"
        />
        <button
          type="button"
          onClick={rightAction}
          aria-label={nextOnLeft ? "上一页" : "下一页"}
          className="size-10 rounded-lg bg-control text-lg hover:bg-border"
        >
          ›
        </button>
        <span className="hidden text-xs text-ink-dim xl:inline">
          {barsPinned ? "右键 收起工具栏" : "右键 钉住工具栏"} · {keysOf("pageLeft")} 翻页 · {keysOf("fullscreen")} 全屏 · 进度自动保存
        </span>
      </div>
    </div>
  );
}

/**
 * 齿轮打开的简易设置（参考 nhentai 的 Reader Settings）：常用的几项 + 快捷键一览。
 * 改快捷键要到顶部的「设置」页。
 */
function ReaderSettingsPanel(props: {
  prefs: ReaderPrefs;
  setPrefs: (patch: Partial<ReaderPrefs>) => void;
  keysOf: (action: ActionId) => string;
  onClose: () => void;
}): React.JSX.Element {
  const { prefs, setPrefs, keysOf, onClose } = props;
  const select = "h-8 rounded-md border border-border bg-control px-2 text-[13px] outline-none";
  const row = (label: string, control: React.ReactNode): React.JSX.Element => (
    <div className="flex items-center justify-between gap-4">
      <span className="font-semibold">{label}</span>
      {control}
    </div>
  );
  return (
    <div
      role="dialog"
      aria-label="阅读器设置"
      onClick={(e) => e.stopPropagation()}
      className="absolute top-full right-3 mt-2 w-[360px] rounded-xl border border-border bg-panel p-5 text-[13px] shadow-2xl"
    >
      <h2 className="mb-4 text-center text-lg font-bold">阅读器设置</h2>
      <div className="flex flex-col gap-3">
        {row(
          "默认阅读方向",
          <select
            value={prefs.defaultDirection}
            onChange={(e) => setPrefs({ defaultDirection: e.target.value as Direction })}
            className={select}
          >
            <option value="ltr">左→右</option>
            <option value="rtl">右→左（日漫）</option>
          </select>,
        )}
        <p className="-mt-2 text-xs text-ink-dim">在顶栏切换过方向的漫画会各自记住，不受这里影响</p>
        {row(
          "点画面翻页",
          <select
            value={prefs.clickZones}
            onChange={(e) => setPrefs({ clickZones: e.target.value as ClickZones })}
            className={select}
          >
            <option value="halves">左半边 / 右半边</option>
            <option value="off">关闭</option>
          </select>,
        )}
        {row(
          "预载",
          <select value={prefs.preload} onChange={(e) => setPrefs({ preload: Number(e.target.value) })} className={select}>
            {[0, 1, 2, 3, 5].map((n) => (
              <option key={n} value={n}>
                {n === 0 ? "不预载" : `${n} 页`}
              </option>
            ))}
          </select>,
        )}
        {row(
          "工具栏收起延迟",
          <select value={prefs.hideDelay} onChange={(e) => setPrefs({ hideDelay: Number(e.target.value) })} className={select}>
            {HIDE_DELAYS.map((n) => (
              <option key={n} value={n}>
                {hideDelayLabel(n)}
              </option>
            ))}
          </select>,
        )}
        {row(
          "捲动距离",
          <select value={prefs.scrollStep} onChange={(e) => setPrefs({ scrollStep: Number(e.target.value) })} className={select}>
            {[0.3, 0.6, 0.9].map((n) => (
              <option key={n} value={n}>
                画面的 {Math.round(n * 100)}%
              </option>
            ))}
          </select>,
        )}
      </div>

      <h3 className="mt-5 mb-2.5 font-bold">快捷键</h3>
      <dl className="grid grid-cols-[auto_1fr] items-center gap-x-4 gap-y-1.5">
        {ALL_ACTIONS.filter((a) => SCOPE_OF[a.id] === "reader").map((action) => (
          <div key={action.id} className="contents">
            <dt className="font-mono text-xs text-accent-hover">{keysOf(action.id) || "—"}</dt>
            <dd>{action.label}</dd>
          </div>
        ))}
        <dt className="font-mono text-xs text-accent-hover">右键</dt>
        <dd>钉住 / 收起工具栏</dd>
      </dl>
      <p className="mt-3 text-xs text-ink-dim">要改快捷键：顶部「设置」→ 快捷键</p>

      <div className="mt-4 flex justify-center">
        <button
          type="button"
          onClick={onClose}
          className="h-9 rounded-lg bg-accent px-5 font-semibold text-white hover:brightness-110"
        >
          关闭
        </button>
      </div>
    </div>
  );
}

/**
 * 单页 / 双页：先量出画面多大，再按「缩放方式 × 倍率」算出每张图的尺寸。
 * 放大后比画面大就可以捲动（上下左右都行）。
 */
function PagedView(props: {
  stageRef: React.RefObject<HTMLDivElement | null>;
  itemId: number;
  pages: number[];
  dir: Direction;
  fit: Fit;
  zoom: number;
  clickable: boolean;
  onClick: (event: React.MouseEvent<HTMLDivElement>) => void;
}): React.JSX.Element {
  const { stageRef, itemId, pages, dir, fit, zoom, clickable, onClick } = props;
  const stage = useSize(stageRef);
  const half = pages.length > 1;
  // 双页时每张图分到一半的宽度
  const boxWidth = (half ? stage.width / 2 : stage.width) * zoom;
  const style: React.CSSProperties =
    fit === "height"
      ? // 高度 = 画面高 × 倍率；太宽时不超过分到的宽度（object-contain 保持比例）
        { height: stage.height * zoom, maxWidth: boxWidth, objectFit: "contain" }
      : fit === "width"
        ? { width: boxWidth, height: "auto" }
        : // 原始大小 × 倍率：用 CSS zoom，不用先知道图片本来多大
          { zoom, maxWidth: "none" };

  return (
    <div
      ref={stageRef}
      onClick={onClick}
      // overscroll-contain：捲到底时不会把捲动传给后面的页面
      className={`min-h-0 flex-1 overflow-auto overscroll-contain select-none ${clickable ? "cursor-pointer" : ""}`}
    >
      {/* m-auto 让比画面小的图置中；比画面大时可以捲到边（右→左时换页后先捲到最右边） */}
      <div className="flex min-h-full w-fit min-w-full">
        {/* 右→左：flex-row-reverse 让阅读顺序的第一页放在右边 */}
        <div className={`m-auto flex ${dir === "rtl" ? "flex-row-reverse" : ""} ${fit === "height" ? "items-center" : "items-start"}`}>
          {stage.height > 0 && pages.map((n) => <PageImage key={n} id={itemId} n={n} style={style} />)}
        </div>
      </div>
    </div>
  );
}

/** 单页 / 双页模式里的一张图 */
function PageImage(props: { id: number; n: number; style: React.CSSProperties }): React.JSX.Element {
  const { id, n, style } = props;
  const [failed, setFailed] = useState(false);
  if (failed) {
    return <div className="flex h-64 w-48 items-center justify-center text-ink-dim">第 {n} 页读不出来</div>;
  }
  return (
    <img
      src={media.page(id, n)}
      alt={`第 ${n} 页`}
      draggable={false}
      onError={() => setFailed(true)}
      style={style}
      className="block"
    />
  );
}

/**
 * 条漫：所有页面由上往下排，滚动阅读。
 * - 图片 lazy 载入：没载入前先占一块（不然几百页一开始高度都是 0，会全部一起载入）
 * - 现在读到哪一页：看画面正中间那条线落在哪一页（IntersectionObserver）
 * - 底部进度条或翻页键换页时，捲到那一页
 */
function StripView(props: {
  scrollRef: React.RefObject<HTMLDivElement | null>;
  item: ItemDetail;
  total: number;
  fit: Fit;
  zoom: number;
  startPage: number;
  onPage: (page: number) => void;
}): React.JSX.Element {
  const { scrollRef, item, total, fit, zoom, startPage, onPage } = props;
  const pageRefs = useRef(new Map<number, HTMLElement>());
  const visible = useRef(startPage);
  const stage = useSize(scrollRef);

  // 打开时、或换页（不是捲动造成的）时，捲到那一页
  useEffect(() => {
    if (startPage !== visible.current || !scrollRef.current?.scrollTop) {
      visible.current = startPage;
      pageRefs.current.get(startPage)?.scrollIntoView({ block: "start" });
    }
  }, [startPage, scrollRef]);

  useEffect(() => {
    const root = scrollRef.current;
    if (!root) return;
    const observer = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (!entry.isIntersecting) continue;
          const n = Number((entry.target as HTMLElement).dataset.page);
          visible.current = n;
          onPage(n);
        }
      },
      // 只看画面正中间那一条线
      { root, rootMargin: "-50% 0px -50% 0px" },
    );
    pageRefs.current.forEach((el) => observer.observe(el));
    return () => observer.disconnect();
  }, [total, onPage, scrollRef]);

  // 每页的宽度：适合宽度 = 画面宽；适合高度 = 舒服的阅读宽度；原始大小 = 图片本身（CSS zoom 放大）
  const width = fit === "width" ? stage.width * zoom : fit === "height" ? Math.min(STRIP_WIDTH, stage.width) * zoom : undefined;
  return (
    <div ref={scrollRef} className="min-h-0 flex-1 overflow-auto overscroll-contain">
      <div className="flex w-fit min-w-full flex-col items-center">
        {stage.width > 0 &&
          Array.from({ length: total }, (_, i) => i + 1).map((n) => (
            <StripPage
              key={n}
              ref={(el) => {
                if (el) pageRefs.current.set(n, el);
                else pageRefs.current.delete(n);
              }}
              id={item.id}
              n={n}
              width={width}
              zoom={fit === "orig" ? zoom : 1}
            />
          ))}
      </div>
    </div>
  );
}

function StripPage(props: {
  ref: React.Ref<HTMLDivElement>;
  id: number;
  n: number;
  /** 页面宽度（像素）；undefined = 原始大小 */
  width: number | undefined;
  zoom: number;
}): React.JSX.Element {
  const { ref, id, n, width, zoom } = props;
  const [loaded, setLoaded] = useState(false);
  return (
    <div ref={ref} data-page={n} style={{ width, minHeight: loaded ? undefined : "60vh" }}>
      <img
        src={media.page(id, n)}
        alt={`第 ${n} 页`}
        loading="lazy"
        draggable={false}
        onLoad={() => setLoaded(true)}
        style={width === undefined ? { zoom, maxWidth: "none" } : undefined}
        className={`block h-auto ${width === undefined ? "" : "w-full"}`}
      />
    </div>
  );
}

