import type { ItemSummary, Kind } from "../api";
import { MangaCard, VideoCard } from "./Cards";

/**
 * 作品网格（筛选页、收藏夹页共用；首页的网格多了多选，另外写在 LibraryHome）。
 * `extra` 可以在每张卡片下面多放一点东西（例如「从收藏夹拿掉」）。
 */
export default function ItemsGrid(props: {
  kind: Kind;
  items: ItemSummary[];
  onOpen: (item: ItemSummary) => void;
  extra?: (item: ItemSummary) => React.ReactNode;
  /** 换了一批资料就换 key，整个网格淡入 */
  animateKey?: string;
}): React.JSX.Element {
  const { kind, items, onOpen, extra, animateKey } = props;
  const isManga = kind === "manga";
  return (
    <div
      key={animateKey}
      className={`grid animate-fade-in ${
        isManga ? "grid-cols-[repeat(auto-fill,minmax(160px,1fr))] gap-4" : "grid-cols-[repeat(auto-fill,minmax(260px,1fr))] gap-x-4 gap-y-6"
      }`}
    >
      {items.map((item) => (
        <div key={item.id} className="flex min-w-0 flex-col gap-1.5">
          {isManga ? <MangaCard item={item} onOpen={() => onOpen(item)} /> : <VideoCard item={item} onOpen={() => onOpen(item)} />}
          {extra?.(item)}
        </div>
      ))}
    </div>
  );
}
