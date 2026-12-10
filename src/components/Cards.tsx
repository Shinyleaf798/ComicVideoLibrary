import { BookOpen, Film } from "lucide-react";
import { media, type ItemSummary } from "../api";
import { formatDuration, resolutionLabel } from "../format";

/** 格式角标：图片文件夹显示「图」，其余显示扩展名 */
function formatBadge(format: string): string {
  return format === "folder" ? "图" : format.toUpperCase();
}

/**
 * 打不开的作品：封面照样显示（缩略图在本机），只是暗一点、加个标记。
 * - 离线：硬盘没接上（接上就好）
 * - 找不到文件：硬盘接着，但上次扫描时文件不在原位
 */
function OfflineBadge(props: { item: ItemSummary }): React.JSX.Element {
  const { item } = props;
  const [text, tip] = item.missing
    ? ["找不到文件", "上次扫描时文件不在原位。搬到别处的话，扫描新位置就会认回来，标签不会丢"]
    : ["离线", `请接上「${item.volumeLabel}」`];
  return (
    <span title={tip} className="absolute bottom-2 left-2 z-10 rounded bg-black/70 px-1.5 py-0.5 text-[11px] text-marker">
      {text}
    </span>
  );
}

/** 漫画卡片：2:3 封面，标题叠在底部（设计稿 Main.dc.html） */
export function MangaCard(props: { item: ItemSummary; onOpen: () => void }): React.JSX.Element {
  const { item, onOpen } = props;
  return (
    <button
      type="button"
      onClick={onOpen}
      title={item.title}
      className={`group relative block aspect-[2/3] overflow-hidden rounded-md bg-control text-left text-white ${
        item.online ? "" : "opacity-60"
      }`}
    >
      {item.hasThumb ? (
        <img
          src={media.thumb(item.id)}
          alt=""
          loading="lazy"
          className="absolute inset-0 size-full object-cover transition-transform group-hover:scale-[1.03]"
        />
      ) : (
        <BookOpen className="absolute top-[38%] left-1/2 size-10 -translate-1/2 text-white/20" aria-hidden="true" />
      )}
      <span className="absolute top-2 left-2 rounded bg-black/60 px-1.5 py-0.5 text-[11px] font-semibold">
        {formatBadge(item.format)}
      </span>
      {item.pageCount != null && (
        <span className="absolute top-2 right-2 rounded bg-black/60 px-1.5 py-0.5 text-[11px]">{item.pageCount}P</span>
      )}
      {!item.online && <OfflineBadge item={item} />}
      <div className="absolute inset-x-0 bottom-0 bg-linear-to-b from-transparent to-black/90 px-2.5 pt-8 pb-2.5">
        <div className="line-clamp-2 text-[13px] leading-snug">{item.title}</div>
      </div>
    </button>
  );
}

/** 视频卡片：16:9 缩略图，左上分辨率、右下时长，标题在下面（设计稿 VideoGrid.dc.html） */
export function VideoCard(props: { item: ItemSummary; onOpen: () => void }): React.JSX.Element {
  const { item, onOpen } = props;
  const resolution = resolutionLabel(item.width, item.height);
  return (
    <button type="button" onClick={onOpen} title={item.title} className="group flex min-w-0 flex-col gap-2 text-left">
      <span
        className={`relative block aspect-video overflow-hidden rounded-md bg-control ${item.online ? "" : "opacity-60"}`}
      >
        {item.hasThumb ? (
          <img
            src={media.thumb(item.id)}
            alt=""
            loading="lazy"
            className="absolute inset-0 size-full object-cover transition-transform group-hover:scale-[1.03]"
          />
        ) : (
          <Film className="absolute top-1/2 left-1/2 size-10 -translate-1/2 text-white/20" aria-hidden="true" />
        )}
        {resolution && (
          <span className="absolute top-2 left-2 rounded bg-black/65 px-1.5 py-0.5 text-[11px] font-semibold">
            {resolution}
          </span>
        )}
        <span className="absolute right-2 bottom-2 rounded bg-black/75 px-1.5 py-0.5 text-[11px] tabular-nums">
          {formatDuration(item.durationS)}
        </span>
        {!item.online && <OfflineBadge item={item} />}
      </span>
      <span className="line-clamp-2 text-[13px] leading-snug group-hover:text-accent-hover">{item.title}</span>
    </button>
  );
}
