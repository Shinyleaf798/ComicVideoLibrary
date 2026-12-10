import { useCallback, useEffect, useRef, useState } from "react";
import { api, onScanProgress, type Kind, type LibraryDir, type ScanProgress } from "./api";
import LibraryDialog from "./components/LibraryDialog";
import LibraryHome from "./components/LibraryHome";
import MangaDetail from "./components/MangaDetail";
import MangaReader from "./components/MangaReader";
import ScanBanner from "./components/ScanBanner";
import SettingsPage from "./components/SettingsPage";
import TopBar from "./components/TopBar";
import VideoPage from "./components/VideoPage";

/** 现在看的是哪一页。页面还不多，不用路由库 */
type View = { name: "home" } | { name: "manga"; id: number } | { name: "video"; id: number } | { name: "settings" };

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

  return (
    <div className="min-h-full">
      <TopBar
        kind={kind}
        onKind={(k) => {
          setKind(k);
          setView({ name: "home" });
        }}
        dirs={dirs}
        onOpenLibrary={() => setShowLibrary(true)}
        settingsOpen={view.name === "settings"}
        onSettings={() => {
          setView({ name: "settings" });
          window.scrollTo({ top: 0 });
        }}
      />
      {scan && <ScanBanner progress={scan} onDismiss={() => setScan(null)} />}

      {/* key 换了（换页面、切换漫画 / 视频）整页重新淡入 */}
      <div key={view.name === "home" ? `home-${kind}` : view.name === "settings" ? "settings" : `${view.name}-${view.id}`} className="animate-fade-in">
      {view.name === "settings" ? (
        <SettingsPage dirs={dirs} scanning={scanning} onAddDir={() => setShowLibrary(true)} />
      ) : view.name === "video" ? (
        <VideoPage id={view.id} onBack={() => setView({ name: "home" })} />
      ) : view.name === "manga" ? (
        <MangaDetail
          id={view.id}
          reloadKey={reloadKey}
          onBack={() => setView({ name: "home" })}
          onRead={(page) => setReader({ id: view.id, page })}
        />
      ) : (
        <LibraryHome
          kind={kind}
          reloadKey={reloadKey}
          onAddDir={() => setShowLibrary(true)}
          onOpen={(item) => {
            setView(item.kind === "manga" ? { name: "manga", id: item.id } : { name: "video", id: item.id });
            window.scrollTo({ top: 0 });
          }}
          onRead={(item) => setReader({ id: item.id, page: item.readPage ?? 1 })}
        />
      )}
      </div>

      {reader && (
        <MangaReader
          id={reader.id}
          startPage={reader.page}
          onClose={() => {
            setReader(null);
            // 回来时「继续阅读」和详情页的进度要更新
            setReloadKey((k) => k + 1);
          }}
        />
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
    </div>
  );
}
