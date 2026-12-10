import { useCallback, useEffect, useRef, useState } from "react";
import { api, onScanProgress, type Kind, type LibraryDir, type ScanProgress } from "./api";
import LibraryDialog from "./components/LibraryDialog";
import LibraryHome from "./components/LibraryHome";
import MangaReader from "./components/MangaReader";
import ScanBanner from "./components/ScanBanner";
import TopBar from "./components/TopBar";
import VideoPage from "./components/VideoPage";

/** 现在看的是哪一页。M0 页面少，不用路由库 */
type View = { name: "home" } | { name: "video"; id: number };

export default function App(): React.JSX.Element {
  const [kind, setKind] = useState<Kind>("manga");
  const [view, setView] = useState<View>({ name: "home" });
  const [readerId, setReaderId] = useState<number | null>(null);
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
      />
      {scan && <ScanBanner progress={scan} onDismiss={() => setScan(null)} />}

      {view.name === "video" ? (
        <VideoPage id={view.id} onBack={() => setView({ name: "home" })} />
      ) : (
        <LibraryHome
          kind={kind}
          reloadKey={reloadKey}
          onAddDir={() => setShowLibrary(true)}
          onOpen={(item) => (item.kind === "manga" ? setReaderId(item.id) : setView({ name: "video", id: item.id }))}
        />
      )}

      {readerId != null && <MangaReader id={readerId} onClose={() => setReaderId(null)} />}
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
