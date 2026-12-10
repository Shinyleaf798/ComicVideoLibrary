import { useEffect, useRef, useState } from "react";
import { Maximize, Pause, Play, RotateCcw, RotateCw, Volume2, VolumeX } from "lucide-react";
import { media, type ItemDetail, type Marker } from "../api";
import { formatDuration } from "../format";

/** 播放速度的选项（点控制栏上的「1.0×」轮流切换） */
const SPEEDS = [1, 1.25, 1.5, 2, 0.5, 0.75];

/**
 * 视频播放器（设计稿 VideoDetail.dc.html 的播放器部分）。
 *
 * - 画面中间：〈 后退 ▶ 播放 / 暂停 〉 快进（步长由外面决定）
 * - 底部：进度条（黄色 = 时间标记，片段整段高亮）+ 播放键、时间、添加标记、速度、音量、全屏
 * - 暂停时、或鼠标在画面上动的时候显示控制，播放中鼠标停 2.5 秒就藏起来
 *
 * `<video>` 元素由外面（VideoPage）建 ref 传进来：快捷键、添加标记都要直接操作它。
 */
export default function VideoPlayer(props: {
  item: ItemDetail;
  videoRef: React.RefObject<HTMLVideoElement | null>;
  containerRef: React.RefObject<HTMLDivElement | null>;
  markers: Marker[];
  step: number;
  volume: number;
  muted: boolean;
  onVolume: (volume: number, muted: boolean) => void;
  onTime: (seconds: number) => void;
  onAddMarker: () => void;
  onToggleFullscreen: () => void;
  onError: () => void;
  /** 载入后从这里开始（继续观看） */
  startAt: number | null;
}): React.JSX.Element {
  const { item, videoRef, containerRef, markers, step, volume, muted, onVolume, onTime, onAddMarker, onToggleFullscreen, onError, startAt } =
    props;
  const [playing, setPlaying] = useState(false);
  const [time, setTime] = useState(0);
  const [duration, setDuration] = useState(item.durationS ?? 0);
  const [speed, setSpeed] = useState(1);
  const [active, setActive] = useState(true);
  const [resumeNote, setResumeNote] = useState<string | null>(null);
  const idleTimer = useRef<number | null>(null);

  // 音量跟着设置
  useEffect(() => {
    const video = videoRef.current;
    if (!video) return;
    video.volume = volume;
    video.muted = muted;
  }, [videoRef, volume, muted]);

  // 鼠标一动就显示控制，停 2.5 秒（播放中）藏起来
  const wake = (): void => {
    setActive(true);
    if (idleTimer.current != null) window.clearTimeout(idleTimer.current);
    idleTimer.current = window.setTimeout(() => setActive(false), 2500);
  };
  useEffect(
    () => () => {
      if (idleTimer.current != null) window.clearTimeout(idleTimer.current);
    },
    [],
  );
  const showControls = !playing || active;

  const toggle = (): void => {
    const video = videoRef.current;
    if (!video) return;
    if (video.paused) void video.play();
    else video.pause();
  };
  const seekBy = (delta: number): void => {
    const video = videoRef.current;
    if (video) video.currentTime = Math.min(Math.max(0, video.currentTime + delta), video.duration || Infinity);
  };

  const pct = (s: number): string => `${duration > 0 ? Math.min(100, (s / duration) * 100) : 0}%`;
  const circle =
    "flex size-14 flex-col items-center justify-center gap-px rounded-full bg-black/55 text-xs font-semibold text-white hover:bg-black/75";

  return (
    <div
      ref={containerRef}
      onMouseMove={wake}
      onMouseLeave={() => setActive(false)}
      className={`group relative aspect-video w-full overflow-hidden rounded-lg bg-black ${showControls ? "" : "cursor-none"}`}
    >
      <video
        ref={videoRef}
        src={media.video(item.id)}
        autoPlay
        playsInline
        onClick={toggle}
        onDoubleClick={onToggleFullscreen}
        onPlay={() => setPlaying(true)}
        onPause={() => setPlaying(false)}
        onTimeUpdate={(e) => {
          setTime(e.currentTarget.currentTime);
          onTime(e.currentTarget.currentTime);
        }}
        onLoadedMetadata={(e) => {
          const video = e.currentTarget;
          setDuration(video.duration);
          // 继续观看：从上次的地方接着放，提示 3 秒
          if (startAt != null && startAt > 0 && startAt < video.duration) {
            video.currentTime = startAt;
            setResumeNote(`从 ${formatDuration(startAt)} 继续播放`);
            window.setTimeout(() => setResumeNote(null), 3000);
          }
        }}
        onError={onError}
        className="size-full"
      />

      {resumeNote && (
        <div className="pointer-events-none absolute top-3 left-3 rounded-md bg-black/70 px-3 py-1.5 text-[13px]">{resumeNote}</div>
      )}

      {/* ---------- 中间：〈 ▶ 〉 ---------- */}
      <div
        className={`pointer-events-none absolute inset-0 flex items-center justify-center gap-8 transition-opacity duration-200 ${
          showControls ? "opacity-100" : "opacity-0"
        }`}
      >
        <button type="button" onClick={() => seekBy(-step)} aria-label={`后退 ${step} 秒`} className={`pointer-events-auto ${circle}`}>
          <RotateCcw className="size-4" aria-hidden="true" />
          {step}
        </button>
        <button
          type="button"
          onClick={toggle}
          aria-label={playing ? "暂停" : "播放"}
          className="pointer-events-auto flex size-[72px] items-center justify-center rounded-full bg-accent/90 text-white hover:bg-accent"
        >
          {playing ? <Pause className="size-8" aria-hidden="true" /> : <Play className="ml-1 size-8" aria-hidden="true" />}
        </button>
        <button type="button" onClick={() => seekBy(step)} aria-label={`快进 ${step} 秒`} className={`pointer-events-auto ${circle}`}>
          <RotateCw className="size-4" aria-hidden="true" />
          {step}
        </button>
      </div>

      {/* ---------- 底部：进度条 + 控制栏 ---------- */}
      <div
        className={`absolute inset-x-0 bottom-0 bg-linear-to-b from-transparent to-black/85 px-4 pt-8 pb-2.5 transition-opacity duration-200 ${
          showControls ? "opacity-100" : "pointer-events-none opacity-0"
        }`}
      >
        <SeekBar
          time={time}
          duration={duration}
          markers={markers}
          pct={pct}
          onSeek={(s) => {
            if (videoRef.current) videoRef.current.currentTime = s;
          }}
        />
        <div className="mt-2 flex items-center gap-3 text-[13px]">
          <button type="button" onClick={toggle} aria-label={playing ? "暂停" : "播放"} className="rounded p-1 hover:bg-white/10">
            {playing ? <Pause className="size-5" aria-hidden="true" /> : <Play className="size-5" aria-hidden="true" />}
          </button>
          <span className="font-mono text-xs tabular-nums">
            {formatDuration(time)} / {formatDuration(duration)}
          </span>
          <span className="flex-1" />
          <button type="button" onClick={onAddMarker} className="rounded px-2 py-1 text-marker hover:bg-white/10">
            ＋ 添加标记
          </button>
          <button
            type="button"
            onClick={() => {
              const next = SPEEDS[(SPEEDS.indexOf(speed) + 1) % SPEEDS.length] ?? 1;
              setSpeed(next);
              if (videoRef.current) videoRef.current.playbackRate = next;
            }}
            title="播放速度（点一下换下一档）"
            className="w-12 rounded py-1 font-mono text-xs hover:bg-white/10"
          >
            {speed.toFixed(speed % 1 === 0 ? 1 : 2)}×
          </button>
          <div className="flex items-center gap-1.5">
            <button
              type="button"
              onClick={() => onVolume(volume, !muted)}
              aria-label={muted ? "取消静音" : "静音"}
              className="rounded p-1 hover:bg-white/10"
            >
              {muted || volume === 0 ? <VolumeX className="size-4" aria-hidden="true" /> : <Volume2 className="size-4" aria-hidden="true" />}
            </button>
            <input
              type="range"
              min={0}
              max={1}
              step={0.05}
              value={muted ? 0 : volume}
              onChange={(e) => onVolume(Number(e.target.value), false)}
              aria-label="音量"
              className="h-1 w-20 cursor-pointer accent-accent"
            />
          </div>
          <button type="button" onClick={onToggleFullscreen} aria-label="全屏" className="rounded p-1 hover:bg-white/10">
            <Maximize className="size-4" aria-hidden="true" />
          </button>
        </div>
      </div>
    </div>
  );
}

/**
 * 进度条：红色 = 已播放；黄色竖条 = 时间标记（点了跳过去）；黄色半透明整段 = 片段标记。
 * 按住可以拖（pointer capture：拖到进度条外面也跟得上）；鼠标停在上面会显示那个位置的时间。
 */
function SeekBar(props: {
  time: number;
  duration: number;
  markers: Marker[];
  pct: (s: number) => string;
  onSeek: (seconds: number) => void;
}): React.JSX.Element {
  const { time, duration, markers, pct, onSeek } = props;
  const [hover, setHover] = useState<number | null>(null);
  const dragging = useRef(false);

  const secondsAt = (event: React.PointerEvent<HTMLDivElement>): number => {
    const rect = event.currentTarget.getBoundingClientRect();
    return Math.min(1, Math.max(0, (event.clientX - rect.left) / rect.width)) * duration;
  };

  return (
    <div
      role="slider"
      aria-label="播放进度"
      aria-valuemin={0}
      aria-valuemax={Math.round(duration)}
      aria-valuenow={Math.round(time)}
      tabIndex={-1}
      onPointerDown={(e) => {
        dragging.current = true;
        e.currentTarget.setPointerCapture(e.pointerId);
        onSeek(secondsAt(e));
      }}
      onPointerMove={(e) => {
        setHover(secondsAt(e));
        if (dragging.current) onSeek(secondsAt(e));
      }}
      onPointerUp={() => (dragging.current = false)}
      onPointerLeave={() => setHover(null)}
      className="group/bar relative h-4 cursor-pointer"
    >
      <div className="absolute inset-x-0 top-1/2 h-1 -translate-y-1/2 rounded bg-white/25 transition-[height] group-hover/bar:h-1.5">
        {markers
          .filter((m) => m.endS != null)
          .map((m) => (
            <div
              key={`range-${m.id}`}
              className="absolute inset-y-0 bg-marker/45"
              style={{ left: pct(m.startS), width: `calc(${pct(m.endS ?? m.startS)} - ${pct(m.startS)})` }}
            />
          ))}
        <div className="absolute inset-y-0 left-0 rounded bg-accent" style={{ width: pct(time) }} />
      </div>
      {markers.map((m) => (
        <button
          key={m.id}
          type="button"
          onPointerDown={(e) => e.stopPropagation()}
          onClick={() => onSeek(m.startS)}
          aria-label={`跳到 ${formatDuration(m.startS)} ${m.label}`}
          title={`${formatDuration(m.startS)} ${m.label}`}
          className="absolute top-0 h-4 w-1.5 -translate-x-1/2 rounded-sm bg-marker hover:scale-x-150"
          style={{ left: pct(m.startS) }}
        />
      ))}
      {hover != null && (
        <div
          className="pointer-events-none absolute -top-7 -translate-x-1/2 rounded bg-black/85 px-1.5 py-0.5 font-mono text-[11px]"
          style={{ left: pct(hover) }}
        >
          {formatDuration(hover)}
        </div>
      )}
    </div>
  );
}
