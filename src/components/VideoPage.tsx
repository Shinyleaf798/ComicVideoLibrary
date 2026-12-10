import { useEffect, useRef, useState } from "react";
import { ArrowLeft, ExternalLink, TriangleAlert } from "lucide-react";
import { api, errorText, media, type ItemDetail } from "../api";
import { formatDate, formatDuration, formatSize, resolutionLabel } from "../format";

/**
 * 视频页（M0 版）：先用浏览器自带的控制栏，验证「media:// + Range」能播、能拖进度条。
 * 设计稿 VideoDetail.dc.html 的〈 ▶ 〉播放器、快进步长、时间标记在 M3 做。
 */
export default function VideoPage(props: { id: number; onBack: () => void }): React.JSX.Element {
  const { id, onBack } = props;
  const [item, setItem] = useState<ItemDetail | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [playError, setPlayError] = useState(false);
  const videoRef = useRef<HTMLVideoElement>(null);

  useEffect(() => {
    api.getItem(id).then(setItem, (e: unknown) => setError(errorText(e)));
    void api.markOpened(id);
  }, [id]);

  const openMpv = (): void => {
    const at = videoRef.current?.currentTime;
    api.openExternal(id, at && at > 0 ? at : undefined).catch((e: unknown) => setError(errorText(e)));
  };

  if (!item) {
    return <main className="mx-auto max-w-[1200px] px-10 py-7 text-ink-dim">{error ?? "载入中…"}</main>;
  }

  // 内置播放器放不了：容器 / 编码不支持（MKV、HEVC），或实际播放时出错
  const cannotPlay = item.playableInline === false || playError;
  const rows: [string, string][] = [
    ["时长", formatDuration(item.durationS)],
    ["分辨率", item.width && item.height ? `${item.width}×${item.height}（${resolutionLabel(item.width, item.height)}）` : "—"],
    ["格式 / 编码", `${item.format.toUpperCase()} / ${item.codec ?? "未知"}`],
    ["大小", formatSize(item.size)],
    ["位置", item.path],
    ["加入时间", formatDate(item.addedAt)],
    ["打开次数", String(item.openCount + 1)],
  ];

  return (
    <main className="mx-auto max-w-[1200px] px-10 pt-5 pb-10">
      <button type="button" onClick={onBack} className="mb-4 flex items-center gap-1.5 text-ink-dim hover:text-ink">
        <ArrowLeft className="size-4" aria-hidden="true" />
        返回视频
      </button>
      <h1 className="mb-4 text-xl font-bold break-all">{item.title}</h1>

      {!item.online ? (
        <div className="flex aspect-video items-center justify-center rounded-lg bg-black text-marker">
          {item.missing ? "上次扫描时找不到这个文件（搬走或删掉了）" : `请接上「${item.volumeLabel}」`}
        </div>
      ) : (
        <video
          ref={videoRef}
          key={item.id}
          src={media.video(item.id)}
          controls
          autoPlay
          onError={() => setPlayError(true)}
          className="aspect-video w-full rounded-lg bg-black"
        />
      )}

      {(cannotPlay || error) && (
        <div className="mt-3 flex items-center gap-3 rounded-lg border border-[#5c4a1f] bg-[#2a2314] px-4 py-3 text-marker">
          <TriangleAlert className="size-4 shrink-0" aria-hidden="true" />
          <span className="flex-1">{error ?? "内置播放器可能放不了这个格式（MKV / HEVC 等）。"}</span>
        </div>
      )}

      <div className="mt-4 flex gap-2">
        <button
          type="button"
          onClick={openMpv}
          disabled={!item.online}
          className="flex h-10 items-center gap-2 rounded-lg border border-border bg-control px-4 enabled:hover:bg-border disabled:opacity-40"
        >
          <ExternalLink className="size-4" aria-hidden="true" />
          用外部播放器打开（mpv）
        </button>
      </div>

      <section className="mt-6 rounded-lg border border-control bg-panel p-5">
        <h2 className="mb-3 font-semibold">文件信息</h2>
        <dl className="grid grid-cols-[96px_1fr] gap-x-4 gap-y-2 text-[13px]">
          {rows.map(([k, v]) => (
            <div key={k} className="contents">
              <dt className="text-ink-dim">{k}</dt>
              <dd className="break-all">{v}</dd>
            </div>
          ))}
        </dl>
      </section>
    </main>
  );
}
