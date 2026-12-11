import { useEffect, useState } from "react";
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
      className={`group relative block aspect-[1/1.414] overflow-hidden rounded-md bg-control text-left text-white ${
        item.online ? "" : "opacity-60"
      }`}
    >
      {item.hasThumb ? (
        <img
          src={media.thumb(item.id)}
          alt=""
          loading="lazy"
          className="absolute inset-0 size-full object-contain transition-transform group-hover:scale-[1.03]"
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

/** 悬停预览一共几帧（和后端 media.rs 的 SPRITE_FRAMES 一样） */
const SPRITE_FRAMES = 12;

/**
 * 视频卡片：16:9 缩略图，左上分辨率、右下时长，标题在下面（设计稿 VideoGrid.dc.html）。
 *
 * **悬停预览**：鼠标停在缩略图上时载入雪碧图（12 帧横排成一长条），
 * 鼠标横向移动就换成对应位置的那一帧 —— 只是改 background-position，不用载入新图片。
 * 雪碧图扫描时就做好了；没做过的第一次停上去会等几秒（后端当场做）。
 */
export function VideoCard(props: { item: ItemSummary; onOpen: () => void }): React.JSX.Element {
  const { item, onOpen } = props;
  const resolution = resolutionLabel(item.width, item.height);
  /** 现在预览第几帧（null = 鼠标不在上面） */
  const [frame, setFrame] = useState<number | null>(null);
  const [spriteReady, setSpriteReady] = useState(false);
  const [spriteFailed, setSpriteFailed] = useState(false);
  const previewing = frame !== null && spriteReady && !spriteFailed;

  // 鼠标第一次停上去才开始载入雪碧图（一页 60 张卡片，不要一开始全部载入）
  useEffect(() => {
    if (frame === null || spriteReady || spriteFailed) return;
    const img = new Image();
    img.onload = () => setSpriteReady(true);
    img.onerror = () => setSpriteFailed(true);
    img.src = media.sprite(item.id);
  }, [frame, spriteReady, spriteFailed, item.id]);

  const onMove = (event: React.MouseEvent<HTMLElement>): void => {
    const rect = event.currentTarget.getBoundingClientRect();
    const x = Math.min(0.999, Math.max(0, (event.clientX - rect.left) / rect.width));
    setFrame(Math.floor(x * SPRITE_FRAMES));
  };

  const watched = item.watchedS && item.durationS ? Math.min(1, item.watchedS / item.durationS) : 0;
  return (
    <button type="button" onClick={onOpen} title={item.title} className="group flex min-w-0 flex-col gap-2 text-left">
      <span
        onMouseMove={item.durationS ? onMove : undefined}
        onMouseLeave={() => setFrame(null)}
        className={`relative block aspect-video overflow-hidden rounded-md bg-control ${item.online ? "" : "opacity-60"}`}
      >
        {item.hasThumb ? (
          <img
            src={media.thumb(item.id)}
            alt=""
            loading="lazy"
            className={`absolute inset-0 size-full object-cover transition-transform group-hover:scale-[1.03] ${previewing ? "invisible" : ""}`}
          />
        ) : (
          <Film className="absolute top-1/2 left-1/2 size-10 -translate-1/2 text-white/20" aria-hidden="true" />
        )}
        {previewing && (
          <span
            aria-hidden="true"
            className="absolute inset-0 bg-black bg-no-repeat"
            style={{
              backgroundImage: `url("${media.sprite(item.id)}")`,
              // 雪碧图是 12 帧宽：背景放大成卡片的 12 倍宽，再按第几帧往左移
              backgroundSize: `${SPRITE_FRAMES * 100}% 100%`,
              backgroundPosition: `${(frame / (SPRITE_FRAMES - 1)) * 100}% 0`,
            }}
          />
        )}
        {resolution && (
          <span className="absolute top-2 left-2 rounded bg-black/65 px-1.5 py-0.5 text-[11px] font-semibold">
            {resolution}
          </span>
        )}
        {frame !== null && !spriteFailed && (
          <span className="absolute top-2 right-2 rounded bg-accent px-1.5 py-0.5 text-[11px] text-white">
            {spriteReady ? `预览 ${frame + 1} / ${SPRITE_FRAMES}` : "预览载入中…"}
          </span>
        )}
        <span className="absolute right-2 bottom-2 rounded bg-black/75 px-1.5 py-0.5 font-mono text-xs">
          {formatDuration(item.durationS)}
        </span>
        {!item.online && <OfflineBadge item={item} />}
        {/* 底部细条：预览时是「预览到哪里」，平常是「看到哪里」 */}
        {(previewing || watched > 0) && (
          <span className="absolute inset-x-0 bottom-0 h-[3px] bg-white/20">
            <span
              className="block h-[3px] bg-accent"
              style={{ width: `${previewing ? ((frame + 0.5) / SPRITE_FRAMES) * 100 : watched * 100}%` }}
            />
          </span>
        )}
      </span>
      <span className="line-clamp-2 text-[13px] leading-snug group-hover:text-accent-hover">{item.title}</span>
    </button>
  );
}

/** 封面（没有缩略图时显示图标）。给几种卡片共用 */
function Cover(props: { item: ItemSummary; className?: string }): React.JSX.Element {
  const { item, className = "" } = props;
  const Icon = item.kind === "manga" ? BookOpen : Film;
  return (
    <span className={`relative block overflow-hidden bg-control ${item.online ? "" : "opacity-60"} ${className}`}>
      {item.hasThumb ? (
        <img
          src={media.thumb(item.id)}
          alt=""
          loading="lazy"
          // 漫画封面完整显示不裁剪（比例不一的留底色）；视频填满
          className={`absolute inset-0 size-full ${item.kind === "manga" ? "object-contain" : "object-cover"}`}
        />
      ) : (
        <Icon className="absolute top-1/2 left-1/2 size-8 -translate-1/2 text-white/20" aria-hidden="true" />
      )}
    </span>
  );
}

/** 随机推荐的卡片：封面在上、标题在下（设计稿 Main.dc.html 的「随机推荐」） */
export function PickCard(props: { item: ItemSummary; onOpen: () => void }): React.JSX.Element {
  const { item, onOpen } = props;
  const isManga = item.kind === "manga";
  return (
    <button type="button" onClick={onOpen} title={item.title} className="group flex min-w-0 flex-col gap-1.5 text-left">
      <span className="relative block">
        <Cover item={item} className={`${isManga ? "aspect-[1/1.414]" : "aspect-video"} rounded-md`} />
        <span className="absolute top-2 right-2 rounded bg-black/60 px-1.5 py-0.5 text-[11px]">
          {isManga ? `${item.pageCount ?? "?"}P` : formatDuration(item.durationS)}
        </span>
        {!item.online && <OfflineBadge item={item} />}
      </span>
      <span className="mt-0.5 truncate text-sm font-semibold group-hover:text-accent-hover">{item.title}</span>
    </button>
  );
}

/**
 * 继续阅读 / 继续观看的卡片：小封面 + 标题 + 进度条 + 看到哪里
 * （设计稿 Main.dc.html 的「继续阅读」、VideoGrid.dc.html 的「继续观看」）
 */
export function ContinueCard(props: { item: ItemSummary; onOpen: () => void }): React.JSX.Element {
  const { item, onOpen } = props;
  const isVideo = item.kind === "video";
  const page = isVideo ? (item.watchedS ?? 0) : (item.readPage ?? 1);
  const total = isVideo ? (item.durationS ?? 1) : (item.pageCount ?? 1);
  const where = isVideo ? `${formatDuration(page)} / ${formatDuration(total)}` : `第 ${page} / ${total} 页`;
  return (
    <button
      type="button"
      onClick={onOpen}
      title={item.title}
      className="flex items-center gap-3 rounded-[10px] border border-control bg-panel p-2.5 text-left hover:border-border"
    >
      <Cover item={item} className={`shrink-0 rounded ${isVideo ? "h-[68px] w-[120px]" : "h-[90px] w-[60px]"}`} />
      <span className="flex min-w-0 flex-1 flex-col gap-1.5">
        <span className="truncate font-semibold">{item.title}</span>
        <span className="h-1 rounded-sm bg-border">
          <span className="block h-1 rounded-sm bg-accent" style={{ width: `${(page / total) * 100}%` }} />
        </span>
        <span className="text-xs text-ink-dim">
          {where}{item.online ? "" : ` · ${item.missing ? "找不到文件" : `请接上「${item.volumeLabel}」`}`}
        </span>
      </span>
    </button>
  );
}
