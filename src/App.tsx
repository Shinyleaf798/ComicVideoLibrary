import { useCallback, useEffect, useRef, useState } from "react";
import {
  api,
  errorText,
  onFetchProgress,
  onScanProgress,
  type FetchProgress,
  type FilterQuery,
  type Kind,
  type LibraryDir,
  type ScanProgress,
} from "./api";
import { FetchBanner, FetchTagSummary } from "./components/FetchBatch";
import CollectionsPage from "./components/CollectionsPage";
import FilterPage from "./components/FilterPage";
import { typingIn } from "./keys";
import { parseConditions } from "./names";
import LibraryDialog from "./components/LibraryDialog";
import LibraryHome from "./components/LibraryHome";
import MangaDetail from "./components/MangaDetail";
import MangaReader from "./components/MangaReader";
import ScanBanner from "./components/ScanBanner";
import SearchPage from "./components/SearchPage";
import SettingsPage from "./components/SettingsPage";
import TagsPage from "./components/TagsPage";
import TopBar from "./components/TopBar";
import VideoPage from "./components/VideoPage";

/** 现在看的是哪一页。页面还不多，不用路由库 */
type View =
  /** page：首页第几页（翻页也记进历史，鼠标后退 = 回上一页）；没有 = 照上次看的那一页 */
  | { name: "home"; page?: number }
  | { name: "manga"; id: number }
  | { name: "video"; id: number }
  | { name: "settings" }
  | { name: "tags" }
  | { name: "collections" }
  | { name: "search"; q: string }
  /** 多条件筛选；从智能收藏夹打开的带着它的 id 和名字 */
  | { name: "filter"; query: FilterQuery; smartId?: number; smartName?: string };

/**
 * 「上一页」用浏览器自己的历史记录（history.pushState）：每换一个画面就记一笔，
 * 「返回」= history.back()。好处是鼠标侧键的「后退」、Alt + ← 也都能用。
 * index 是第几笔：第 0 笔（刚打开软件）再按返回就回首页，不会退出页面。
 */
interface Place {
  view: View;
  kind: Kind;
  /** 阅读器开着（也记进历史：按鼠标「后退」= 关掉阅读器） */
  reader: { id: number; page: number } | null;
  index: number;
  /** 离开这一笔时捲到哪里（后退回来时首页照这个捲回去） */
  scrollY?: number;
}

function currentPlace(): Place | null {
  const state = window.history.state as Place | null;
  return state && typeof state.index === "number" ? state : null;
}

export default function App(): React.JSX.Element {
  const [kind, setKind] = useState<Kind>("manga");
  const [view, setView] = useState<View>({ name: "home" });
  /** 阅读器盖在页面上面（关掉回到原来那一页） */
  const [reader, setReader] = useState<{ id: number; page: number } | null>(null);
  const [dirs, setDirs] = useState<LibraryDir[]>([]);
  const [showLibrary, setShowLibrary] = useState(false);
  const [scan, setScan] = useState<ScanProgress | null>(null);
  /** 网格的「重新查一次」开关：数字变了 LibraryHome 就重查 */
  const [reloadKey, setReloadKey] = useState(0);
  const lastReload = useRef(0);

  // ---------- 换画面 / 返回 ----------
  /** 去一个新画面（记一笔历史） */
  const go = useCallback(
    (next: View, nextKind: Kind = kind, nextReader: Place["reader"] = null) => {
      const here = currentPlace();
      // 先把现在捲到哪里记在这一笔上，后退回来时用得到
      if (here) window.history.replaceState({ ...here, scrollY: window.scrollY } satisfies Place, "");
      const index = (here?.index ?? 0) + 1;
      window.history.pushState({ view: next, kind: nextKind, reader: nextReader, index } satisfies Place, "");
      setView(next);
      setKind(nextKind);
      setReader(nextReader);
      // 打开阅读器时后面的页面不动；其他换画面都从最上面开始（首页会自己捲回原来的位置）
      if (!nextReader) window.scrollTo({ top: 0 });
    },
    [kind],
  );

  /** 改现在这个画面（不多记一笔历史）：筛选页改条件时用，不然改一个条件就要多按一次返回 */
  const replace = useCallback(
    (next: View) => {
      const place = currentPlace();
      window.history.replaceState({ view: next, kind, reader: null, index: place?.index ?? 0 } satisfies Place, "");
      setView(next);
    },
    [kind],
  );

  /** 返回上一个画面；已经是第一笔就回首页 */
  const back = useCallback(() => {
    if ((currentPlace()?.index ?? 0) > 0) window.history.back();
    else go({ name: "home" });
  }, [go]);

  // 现在是哪个画面（popstate 时判断「画面换了没有」用：只是关掉阅读器的话，底下的页面不要捲回顶部）
  const viewKey = (v: View, k: Kind): string =>
    v.name === "home"
      ? `home-${k}`
      : v.name === "settings" || v.name === "tags" || v.name === "collections" || v.name === "filter"
        ? v.name
        : v.name === "search"
          ? `search-${k}-${v.q}`
          : `${v.name}-${v.id}`;
  const currentKey = useRef(viewKey(view, kind));
  currentKey.current = viewKey(view, kind);

  // 浏览器的「后退 / 前进」（返回按钮、鼠标侧键、Alt + ←）都会走到这里
  useEffect(() => {
    if (!currentPlace()) {
      window.history.replaceState({ view: { name: "home" }, kind: "manga", reader: null, index: 0 } satisfies Place, "");
    }
    const onPop = (): void => {
      const place = currentPlace();
      if (!place) return;
      const changed = viewKey(place.view, place.kind) !== currentKey.current;
      setView(place.view);
      setKind(place.kind);
      setReader(place.reader);
      // 关掉阅读器、回到详情页或首页时，进度要更新
      setReloadKey((k) => k + 1);
      // 换到别的画面才捲回顶部（首页会自己捲回原来的位置）
      if (changed && place.view.name !== "home") window.scrollTo({ top: 0 });
    };
    window.addEventListener("popstate", onPop);
    return () => window.removeEventListener("popstate", onPop);
  }, []);

  const loadDirs = useCallback(() => {
    api.listLibraryDirs().then(setDirs, console.error);
  }, []);

  useEffect(() => {
    loadDirs();
    // 硬盘随时可能接上或拔掉：每 10 秒看一次在线状态
    const timer = window.setInterval(loadDirs, 10_000);
    return () => window.clearInterval(timer);
  }, [loadDirs]);

  useEffect(() => {
    const unlisten = onScanProgress((progress) => {
      setScan(progress);
      const finished = progress.phase !== "discover" && progress.phase !== "process";
      // 扫描中每 2 秒刷新一次网格（边扫边长出来），结束时再刷一次
      if (finished || Date.now() - lastReload.current > 2000) {
        lastReload.current = Date.now();
        setReloadKey((k) => k + 1);
      }
      if (finished) loadDirs();
    });
    return () => {
      void unlisten.then((off) => off());
    };
  }, [loadDirs]);

  const scanning = scan?.phase === "discover" || scan?.phase === "process";

  // ---------- 批量抓资料的进度；抓完列出这次抓到的 tag ----------
  const [fetchProgress, setFetchProgress] = useState<FetchProgress | null>(null);
  const [tagSummary, setTagSummary] = useState<FetchProgress["tags"] | null>(null);
  useEffect(() => {
    const unlisten = onFetchProgress((p) => {
      setFetchProgress(p);
      if (!p.running) {
        setReloadKey((k) => k + 1);
        if (p.tags.length > 0) setTagSummary(p.tags);
      }
    });
    return () => {
      void unlisten.then((off) => off());
    };
  }, []);

  // ---------- 提示（右下角，几秒后消失） ----------
  const [toast, setToast] = useState<string | null>(null);
  const showToast = useCallback((text: string) => {
    setToast(text);
    window.setTimeout(() => setToast((t) => (t === text ? null : t)), 3500);
  }, []);

  // ---------- Ctrl+Z：撤销上一次批量操作（焦点在输入框时不管，让输入框自己撤销） ----------
  useEffect(() => {
    const onKey = (event: KeyboardEvent): void => {
      if (!(event.ctrlKey || event.metaKey) || event.key.toLowerCase() !== "z" || event.shiftKey || typingIn(event.target)) return;
      event.preventDefault();
      api.undoBatch().then(
        (label) => {
          showToast(label ? `已撤销：${label}` : "没有可以撤销的批量操作");
          if (label) setReloadKey((k) => k + 1);
        },
        (e: unknown) => showToast(errorText(e)),
      );
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [showToast]);

  // ---------- 搜索框：普通搜索，或筛选写法（作者:某人  -标签:全彩） ----------
  const [filterSyntax, setFilterSyntax] = useState("");
  const onSearch = useCallback(
    async (text: string) => {
      const conditions = parseConditions(text);
      if (!conditions) return go({ name: "search", q: text });
      const include: number[] = [];
      const exclude: number[] = [];
      for (const c of conditions) {
        const [found] = await api.suggestEntities(kind, c.kind, c.value, 1);
        if (!found) {
          showToast(`找不到「${c.value}」，改用普通搜索`);
          return go({ name: "search", q: text });
        }
        (c.exclude ? exclude : include).push(found.id);
      }
      go({ name: "filter", query: { kind, include, exclude, mode: "all" } });
    },
    [go, kind, showToast],
  );
  const openFilter = (query: FilterQuery): void => go({ name: "filter", query }, query.kind);

  return (
    <div className="min-h-full">
      <TopBar
        kind={kind}
        onKind={(k) => go({ name: "home" }, k)}
        dirs={dirs}
        onOpenLibrary={() => setShowLibrary(true)}
        settingsOpen={view.name === "settings"}
        onSettings={() => go({ name: "settings" })}
        tagsOpen={view.name === "tags"}
        onTags={() => go({ name: "tags" })}
        collectionsOpen={view.name === "collections"}
        onCollections={() => go({ name: "collections" })}
        query={view.name === "search" ? view.q : view.name === "filter" ? filterSyntax : ""}
        onSearch={(q) => void onSearch(q)}
      />
      {scan && <ScanBanner progress={scan} onDismiss={() => setScan(null)} />}
      {tagSummary && <FetchTagSummary tags={tagSummary} onClose={() => setTagSummary(null)} />}

      {/* key 换了（换页面、切换漫画 / 视频）整页重新淡入 */}
      <div key={viewKey(view, kind)} className="animate-fade-in">
      {view.name === "filter" ? (
        <FilterPage
          query={view.query}
          smartId={view.smartId}
          smartName={view.smartName}
          onChange={(query) => replace({ ...view, query })}
          onOpen={(item) => go(item.kind === "manga" ? { name: "manga", id: item.id } : { name: "video", id: item.id })}
          onSyntax={setFilterSyntax}
        />
      ) : view.name === "collections" ? (
        <CollectionsPage
          scope={kind}
          onScope={(k) => go({ name: "collections" }, k)}
          onOpen={(item) => go(item.kind === "manga" ? { name: "manga", id: item.id } : { name: "video", id: item.id })}
          onOpenSmart={(c) => c.query && go({ name: "filter", query: c.query, smartId: c.id, smartName: c.name }, c.kind)}
        />
      ) : view.name === "search" ? (
        <SearchPage
          query={view.q}
          kind={kind}
          onKind={(k) => go({ name: "search", q: view.q }, k)}
          onSearch={(q) => go({ name: "search", q })}
          onOpenEntity={(e) => openFilter({ kind: e.scope, include: [e.id], exclude: [], mode: "all" })}
          onOpen={(item) => go(item.kind === "manga" ? { name: "manga", id: item.id } : { name: "video", id: item.id })}
        />
      ) : view.name === "tags" ? (
        <TagsPage
          scope={kind}
          onScope={(k) => go({ name: "tags" }, k)}
          onOpenEntity={(e) => openFilter({ kind: e.scope, include: [e.id], exclude: [], mode: "all" })}
        />
      ) : view.name === "settings" ? (
        <SettingsPage dirs={dirs} scanning={scanning} onAddDir={() => setShowLibrary(true)} />
      ) : view.name === "video" ? (
        <VideoPage
          id={view.id}
          onBack={back}
          onOpen={(item) => go({ name: "video", id: item.id })}
          onFilter={openFilter}
        />
      ) : view.name === "manga" ? (
        <MangaDetail
          id={view.id}
          reloadKey={reloadKey}
          onBack={back}
          onHome={() => go({ name: "home" }, "manga")}
          onRead={(page) => go(view, kind, { id: view.id, page })}
          onFilter={openFilter}
          onOpen={(item) => go(item.kind === "manga" ? { name: "manga", id: item.id } : { name: "video", id: item.id })}
        />
      ) : (
        <LibraryHome
          kind={kind}
          page={view.name === "home" ? view.page : undefined}
          // 翻页记一笔历史（鼠标后退回上一页）。现在这一笔还没记页码（例如刚打开软件）就先补上，
          // 不然后退回来不知道是第几页
          onPage={(n, from) => {
            if (view.name === "home" && view.page == null) replace({ name: "home", page: from });
            go({ name: "home", page: n });
          }}
          reloadKey={reloadKey}
          onAddDir={() => setShowLibrary(true)}
          onOpen={(item) => go(item.kind === "manga" ? { name: "manga", id: item.id } : { name: "video", id: item.id })}
          onRead={(item) => go(view, kind, { id: item.id, page: item.readPage ?? 1 })}
        />
      )}
      </div>

      {reader && (
        <MangaReader
          id={reader.id}
          startPage={reader.page}
          // 关阅读器 = 返回上一笔（进度的刷新在 popstate 里做）
          onClose={back}
        />
      )}
      {toast && (
        <div role="status" className="fixed right-6 bottom-6 z-50 animate-fade-in rounded-lg border border-border bg-panel px-4 py-3 text-[13px] shadow-2xl">
          {toast}
        </div>
      )}
      {showLibrary && (
        <LibraryDialog
          dirs={dirs}
          scanning={scanning}
          onClose={() => setShowLibrary(false)}
          onStarted={() => {
            setShowLibrary(false);
            loadDirs();
          }}
        />
      )}
      {/* 抓取进度条固定在底部；底下留同样的空间，最后一排不会被挡住 */}
      {fetchProgress && (
        <>
          <div className="h-24" aria-hidden="true" />
          <FetchBanner progress={fetchProgress} onDismiss={() => setFetchProgress(null)} />
        </>
      )}
    </div>
  );
}
