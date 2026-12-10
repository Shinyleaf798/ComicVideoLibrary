import { useCallback, useEffect, useRef, useState } from "react";
import { ArrowLeft, ExternalLink, FolderOpen, Star, TriangleAlert } from "lucide-react";
import { api, errorText, media, type FilterQuery, type ItemDetail, type ItemSummary, type Marker } from "../api";
import { formatDate, formatDuration, formatSize, resolutionLabel } from "../format";
import { actionFor, keyLabel, keyName, typingIn, useKeyMap, type ActionId } from "../keys";
import { useSetting } from "../settings";
import AddToCollection from "./AddToCollection";
import SourcesSection from "./SourcesSection";
import ItemNames from "./ItemNames";
import MarkerList from "./MarkerList";
import Segmented from "./Segmented";
import VideoPlayer from "./VideoPlayer";

/** 视频的设置（所有视频通用，存在设置的 `video`） */
interface VideoPrefs {
  /** 快进 / 后退一次几秒 */
  step: number;
  volume: number;
  muted: boolean;
  /** 时间标记列表要不要展开 */
  markersOpen: boolean;
}
const DEFAULT_VIDEO: VideoPrefs = { step: 5, volume: 1, muted: false, markersOpen: true };
const STEPS: [number, string][] = [3, 5, 10, 15, 30].map((n) => [n, `${n} 秒`]);

/** 播放中每隔几秒存一次进度 */
const SAVE_EVERY_S = 5;

/**
 * 视频详情页（设计稿 VideoDetail.dc.html）：播放器、快进步长、时间标记、标题、评分、文件信息、相关视频。
 * 标签（M4）、收藏夹（M5）、来源（M6）先放占位。
 */
export default function VideoPage(props: {
  id: number;
  /** 返回上一页（点相关视频换过来的，就回到上一个视频） */
  onBack: () => void;
  onOpen: (item: ItemSummary) => void;
  /** 选了几个标签后「同时搜索这 N 个条件」 */
  onFilter: (query: FilterQuery) => void;
}): React.JSX.Element {
  const { id, onBack, onOpen, onFilter } = props;
  const [item, setItem] = useState<ItemDetail | null>(null);
  const [markers, setMarkers] = useState<Marker[]>([]);
  const [related, setRelated] = useState<ItemSummary[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [playError, setPlayError] = useState(false);
  const [now, setNow] = useState(0);
  const [editingId, setEditingId] = useState<number | null>(null);
  const [thumbVersion, setThumbVersion] = useState(0);
  const [customStep, setCustomStep] = useState("");
  const [addingToCollection, setAddingToCollection] = useState(false);
  const [prefs, setPrefs] = useSetting<VideoPrefs>("video", DEFAULT_VIDEO);
  const [keyMap] = useKeyMap();
  const videoRef = useRef<HTMLVideoElement>(null);
  const containerRef = useRef<HTMLDivElement>(null);
  const lastSaved = useRef(0);
  const nowRef = useRef(0);
  const step = Math.max(1, prefs.step);

  useEffect(() => {
    // 换了一个视频（例如点了相关视频）：上一个的播放位置不能算到这一个头上
    nowRef.current = 0;
    lastSaved.current = 0;
    setNow(0);
    setItem(null);
    setPlayError(false);
    setEditingId(null);
    api.getItem(id).then(setItem, (e: unknown) => setError(errorText(e)));
    api.listMarkers(id).then(setMarkers, console.error);
    api.relatedItems(id, 12).then(setRelated, console.error);
    void api.markOpened(id);
  }, [id]);

  // ---------- 观看进度：播放中每 5 秒、暂停、离开页面时存 ----------
  const onTime = useCallback(
    (seconds: number) => {
      nowRef.current = seconds;
      setNow(seconds);
      if (Math.abs(seconds - lastSaved.current) >= SAVE_EVERY_S) {
        lastSaved.current = seconds;
        void api.saveWatchProgress(id, seconds);
      }
    },
    [id],
  );
  useEffect(() => {
    const video = videoRef.current;
    const onPause = (): void => void api.saveWatchProgress(id, nowRef.current);
    video?.addEventListener("pause", onPause);
    return () => {
      video?.removeEventListener("pause", onPause);
      if (nowRef.current > 0) void api.saveWatchProgress(id, nowRef.current);
    };
  }, [id, item]);

  const external = item?.playableInline === false || playError;

  const openMpv = useCallback(
    (at?: number) => {
      api.openExternal(id, at && at > 0 ? at : undefined).catch((e: unknown) => setError(errorText(e)));
    },
    [id],
  );

  // ---------- 时间标记 ----------
  const addMarker = useCallback(async () => {
    try {
      const marker = await api.addMarker(id, Math.round(nowRef.current * 10) / 10, null, "");
      setMarkers((list) => [...list, marker].sort((a, b) => a.startS - b.startS));
      setPrefs({ markersOpen: true });
      setEditingId(marker.id); // 加好马上可以取名字（不想取就按 Esc）
    } catch (e) {
      setError(errorText(e));
    }
  }, [id, setPrefs]);

  const saveMarker = async (m: Marker, startS: number, endS: number | null, label: string): Promise<void> => {
    const updated = await api.updateMarker(m.id, startS, endS, label);
    setMarkers((list) => list.map((x) => (x.id === m.id ? updated : x)).sort((a, b) => a.startS - b.startS));
    setThumbVersion((v) => v + 1);
  };

  const deleteMarker = (m: Marker): void => {
    api.deleteMarker(m.id).then(
      () => setMarkers((list) => list.filter((x) => x.id !== m.id)),
      (e: unknown) => setError(errorText(e)),
    );
  };

  const jump = (m: Marker): void => {
    if (external) return openMpv(m.startS);
    const video = videoRef.current;
    if (!video) return;
    video.currentTime = m.startS;
    void video.play();
  };

  // ---------- 全屏、快捷键 ----------
  const toggleFullscreen = useCallback(() => {
    if (document.fullscreenElement) void document.exitFullscreen();
    else void containerRef.current?.requestFullscreen();
  }, []);

  useEffect(() => {
    const seekBy = (delta: number): void => {
      const video = videoRef.current;
      if (video) video.currentTime = Math.min(Math.max(0, video.currentTime + delta), video.duration || Infinity);
    };
    const setVolume = (delta: number): void =>
      setPrefs({ volume: Math.round(Math.min(1, Math.max(0, prefs.volume + delta)) * 100) / 100, muted: false });
    const handlers: Partial<Record<ActionId, () => void>> = {
      videoBack: () => seekBy(-step),
      videoForward: () => seekBy(step),
      videoPlay: () => {
        const video = videoRef.current;
        if (!video) return;
        if (video.paused) void video.play();
        else video.pause();
      },
      videoMarker: () => void addMarker(),
      videoFullscreen: toggleFullscreen,
      videoVolumeUp: () => setVolume(0.1),
      videoVolumeDown: () => setVolume(-0.1),
    };
    const onKey = (event: KeyboardEvent): void => {
      if (typingIn(event.target)) return;
      const name = keyName(event);
      const action = name ? actionFor(keyMap, name, "video") : null;
      if (!action) return;
      event.preventDefault();
      handlers[action]?.();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [keyMap, step, prefs.volume, setPrefs, addMarker, toggleFullscreen]);

  if (!item) {
    return <main className="mx-auto max-w-[1200px] px-10 py-7 text-ink-dim">{error ?? "载入中…"}</main>;
  }

  const keysOf = (action: ActionId): string => (keyMap[action] ?? []).map(keyLabel).join(" / ");
  const watchedAt =
    item.watchedS && item.durationS && item.watchedS >= 10 && item.watchedS < item.durationS * 0.95 ? item.watchedS : null;

  const rate = (n: number): void => {
    const next = item.rating === n ? null : n; // 再点同一颗星 = 清除
    setItem({ ...item, rating: next });
    api.setRating(item.id, next).catch((e: unknown) => setError(errorText(e)));
  };

  const info: [string, string][] = [
    ["格式", `${item.format.toUpperCase()} · ${item.codec?.toUpperCase() ?? "未知编码"}`],
    ["分辨率", item.width && item.height ? `${item.width} × ${item.height}（${resolutionLabel(item.width, item.height)}）` : "—"],
    ["时长", formatDuration(item.durationS)],
    ["大小", formatSize(item.size)],
    ["添加于", formatDate(item.addedAt).slice(0, 10)],
    ["打开次数", String(item.openCount + 1)],
  ];

  return (
    <main className="mx-auto flex max-w-[1200px] flex-wrap items-start gap-6 px-10 pt-5 pb-10">
      <section className="flex min-w-0 flex-[1_1_600px] flex-col gap-4">
        <button
          type="button"
          onClick={onBack}
          title="返回上一页（鼠标侧键 / Alt + ← 也可以）"
          className="flex w-fit items-center gap-1.5 text-ink-dim hover:text-ink"
        >
          <ArrowLeft className="size-4" aria-hidden="true" />
          返回
        </button>

        {!item.online ? (
          <div className="flex aspect-video items-center justify-center rounded-lg bg-black text-marker">
            {item.missing ? "上次扫描时找不到这个文件（搬走或删掉了）" : `请接上「${item.volumeLabel}」`}
          </div>
        ) : (
          <VideoPlayer
            key={item.id}
            item={item}
            videoRef={videoRef}
            containerRef={containerRef}
            markers={markers}
            step={step}
            volume={prefs.volume}
            muted={prefs.muted}
            onVolume={(volume, muted) => setPrefs({ volume, muted })}
            onTime={onTime}
            onAddMarker={() => void addMarker()}
            onToggleFullscreen={toggleFullscreen}
            onError={() => setPlayError(true)}
            startAt={watchedAt}
          />
        )}

        {/* 内置播放器放不了（MKV / HEVC 等）：提示用 mpv */}
        {item.online && external && (
          <div className="flex flex-wrap items-center gap-3 rounded-lg border border-[#5c4a1f] bg-[#2a2314] px-4 py-3 text-marker">
            <TriangleAlert className="size-4 shrink-0" aria-hidden="true" />
            <span className="flex-1">
              这个文件是 {item.format.toUpperCase()} / {item.codec?.toUpperCase() ?? "未知编码"}，内置播放器可能无法播放。
              时间标记点了会用 mpv 从那里开始放。
            </span>
            <button
              type="button"
              onClick={() => openMpv(watchedAt ?? undefined)}
              className="h-9 rounded-lg bg-marker px-4 font-semibold text-black hover:brightness-110"
            >
              用外部播放器打开（mpv）
            </button>
          </div>
        )}

        {/* 快进 / 后退步长 */}
        <div className="flex flex-wrap items-center gap-3 text-[13px]">
          <span className="text-ink-dim">
            {keysOf("videoBack")} 后退 · {keysOf("videoForward")} 快进，每次
          </span>
          <Segmented label="快进后退步长" options={STEPS} value={step} onChange={(n) => setPrefs({ step: n })} />
          <label className="flex items-center gap-1.5 text-ink-dim">
            自定义
            <input
              type="number"
              min={1}
              max={600}
              value={customStep}
              placeholder={String(step)}
              onChange={(e) => setCustomStep(e.target.value)}
              onBlur={() => {
                const n = Math.round(Number(customStep));
                if (n >= 1 && n <= 600) setPrefs({ step: n });
                setCustomStep("");
              }}
              onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
              className="h-8 w-16 rounded-md border border-border bg-control px-2 text-ink outline-none focus:border-accent"
            />
            秒
          </label>
          <span className="text-xs text-ink-dim">· 设置会记住，所有视频通用</span>
        </div>

        <MarkerList
          markers={markers}
          open={prefs.markersOpen}
          onToggle={() => setPrefs({ markersOpen: !prefs.markersOpen })}
          now={now}
          editingId={editingId}
          setEditingId={setEditingId}
          thumbVersion={thumbVersion}
          onAdd={() => void addMarker()}
          onJump={jump}
          onSave={saveMarker}
          onDelete={deleteMarker}
          external={external}
        />

        <h1 className="text-[22px] leading-snug font-bold break-words">{item.title}</h1>
        <div className="flex items-center gap-1 text-[13px] text-ink-dim">
          <span className="mr-1.5">我的评分</span>
          {[1, 2, 3, 4, 5].map((n) => (
            <button key={n} type="button" onClick={() => rate(n)} aria-label={`评 ${n} 星`} className="p-0.5">
              <Star
                className={`size-5 ${item.rating && n <= item.rating ? "fill-marker text-marker" : "text-border"}`}
                aria-hidden="true"
              />
            </button>
          ))}
          <span className="ml-1.5">{item.rating ? `${item.rating} 星` : "未评分"}</span>
        </div>

        <ItemNames
          itemId={item.id}
          kind="video"
          onFilter={onFilter}
          onTitlesChanged={() => api.getItem(id).then(setItem, console.error)}
        />

        <div className="grid grid-cols-[repeat(auto-fill,minmax(150px,1fr))] gap-3 rounded-lg border border-control bg-panel px-4 py-3.5 text-[13px]">
          {info.map(([label, value]) => (
            <div key={label}>
              <div className="text-xs text-ink-dim">{label}</div>
              <div className="mt-0.5">{value}</div>
            </div>
          ))}
          <div className="col-span-full">
            <div className="text-xs text-ink-dim">位置</div>
            <div className="mt-0.5 break-all">{item.location}</div>
          </div>
          <SourcesSection itemId={item.id} onOpen={onOpen} />
        </div>

        <div className="flex flex-wrap gap-2.5">
          <button
            type="button"
            disabled={!item.online}
            onClick={() => openMpv(nowRef.current)}
            className="flex h-10 items-center gap-2 rounded-lg border border-border bg-control px-4 enabled:hover:bg-border disabled:opacity-40"
          >
            <ExternalLink className="size-4" aria-hidden="true" />
            用 mpv 从当前时间打开
          </button>
          <button
            type="button"
            disabled={!item.online}
            onClick={() => api.showInFolder(item.id).catch((e: unknown) => setError(errorText(e)))}
            className="flex h-10 items-center gap-2 rounded-lg border border-border px-4 enabled:hover:bg-control disabled:opacity-40"
          >
            <FolderOpen className="size-4" aria-hidden="true" />
            在资源管理器中显示
          </button>
          <button
            type="button"
            onClick={() => setAddingToCollection(true)}
            className="h-10 rounded-lg border border-border px-4 hover:bg-control"
          >
            ＋ 加入收藏夹
          </button>
        </div>
        {error && <p className="rounded-lg bg-selected px-3 py-2 text-accent-hover">{error}</p>}
      </section>

      {/* ---------- 相关视频 ---------- */}
      <aside className="flex max-w-[360px] min-w-0 flex-[1_1_300px] flex-col gap-3.5">
        <h2 className="text-base font-bold">
          相关视频 <span className="text-xs font-normal text-ink-dim">同一个文件夹（有标签后改成按共同标签排序）</span>
        </h2>
        {related.length === 0 && <p className="text-[13px] text-ink-dim">没有其他视频</p>}
        {related.map((r) => (
          <button key={r.id} type="button" onClick={() => onOpen(r)} className="group flex gap-3 text-left">
            <span className={`relative h-[90px] w-40 shrink-0 overflow-hidden rounded-md bg-control ${r.online ? "" : "opacity-60"}`}>
              {r.hasThumb && <img src={media.thumb(r.id)} alt="" loading="lazy" className="size-full object-cover" />}
              <span className="absolute right-1 bottom-1 rounded bg-black/75 px-1 font-mono text-[11px]">
                {formatDuration(r.durationS)}
              </span>
            </span>
            <span className="flex min-w-0 flex-col gap-1">
              <span className="line-clamp-2 text-[13px] leading-snug group-hover:text-accent-hover">{r.title}</span>
              <span className="text-xs text-ink-dim">{resolutionLabel(r.width, r.height) ?? ""}</span>
            </span>
          </button>
        ))}
      </aside>
      {addingToCollection && <AddToCollection itemId={item.id} kind="video" onClose={() => setAddingToCollection(false)} />}
    </main>
  );
}
