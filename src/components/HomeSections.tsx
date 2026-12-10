import { useCallback, useEffect, useState } from "react";
import { RefreshCw } from "lucide-react";
import { api, type ItemSummary, type Kind, type SortKey } from "../api";
import { useSetting } from "../settings";
import { ContinueCard, PickCard } from "./Cards";
import Segmented from "./Segmented";

/** 继续阅读（漫画）/ 继续观看（视频）。没有看到一半的就整块不显示 */
export function ContinueSection(props: {
  kind: Kind;
  reloadKey: number;
  onRead: (item: ItemSummary) => void;
}): React.JSX.Element | null {
  const { kind, reloadKey, onRead } = props;
  const [items, setItems] = useState<ItemSummary[]>([]);
  const [home] = useSetting<HomePrefs>("home", DEFAULT_HOME);

  useEffect(() => {
    api.continueItems(kind, 4).then(setItems, console.error);
  }, [kind, reloadKey]);

  if (items.length === 0 || !home.showContinue) return null;
  return (
    <section className="mb-8">
      <h2 className="mb-3.5 text-lg font-bold">
        {kind === "manga" ? "继续阅读" : "继续观看"}{" "}
        <span className="text-[13px] font-normal text-ink-dim">
          {kind === "manga" ? "从上次停下的地方接着读" : "从上次停下的地方接着看"}
        </span>
      </h2>
      <div className="grid grid-cols-[repeat(auto-fill,minmax(260px,1fr))] gap-3">
        {items.map((item) => (
          <ContinueCard key={item.id} item={item} onOpen={() => onRead(item)} />
        ))}
      </div>
    </section>
  );
}

/**
 * 随机推荐抽到的结果（漫画、视频各一份）。放在组件外面：进详情页再回来、切换漫画 / 视频时
 * 组件会被卸载或换 kind，结果照样还在；重开软件才会清空。
 *
 * 不管显示 5 部还是 10 部，背后一律抽 10 部记着，画面上只露出前 5 或前 10 部：
 * 切换 5 / 10 部不会换内容，只有「换一批」才会 10 部一起换。
 */
const picksCache = new Map<Kind, ItemSummary[]>();
/** 背后固定抽几部（= 能显示的最多部数） */
const PICK_SIZE = 10;
/** 正在抽的（React 开发模式会把 effect 跑两次，避免同时补抽两次、补出重复的） */
const picking = new Set<Kind>();

/** 首页的设置（设置页也能改） */
export interface HomePrefs {
  randomCount: 5 | 10;
  /** 首页显示「继续阅读」 */
  showContinue: boolean;
  /** 网格的排序（漫画、视频各自记） */
  sort: Record<Kind, SortKey>;
  /** 网格每行几部；0 = 自动（漫画、视频各自记） */
  columns: Record<Kind, number>;
}
export const DEFAULT_HOME: HomePrefs = {
  randomCount: 5,
  showContinue: true,
  sort: { manga: "added", video: "added" },
  columns: { manga: 0, video: 0 },
};

/**
 * 随机推荐：5 或 10 部（记在设置里）、「换一批」。优先挑从没打开过的。
 * 没有背景框，和下面的网格同宽（设计稿的要求）。
 */
export function RandomSection(props: {
  kind: Kind;
  total: number;
  reloadKey: number;
  onOpen: (item: ItemSummary) => void;
}): React.JSX.Element | null {
  const { kind, total, reloadKey, onOpen } = props;
  const [home, setHome, ready] = useSetting<HomePrefs>("home", DEFAULT_HOME);
  const count = home.randomCount === 10 ? 10 : 5;
  // 抽到的结果在组件外面的 picksCache 里；这个数字只是「抽完了，重画一次」的开关
  const [, setRedraw] = useState(0);
  const items = (picksCache.get(kind) ?? []).slice(0, count);

  /** 抽：`keep` 是要保留的（补抽时不会再抽到它们），抽到的接在后面 */
  const pick = useCallback(
    (keep: ItemSummary[], need: number) => {
      if (picking.has(kind)) return;
      picking.add(kind);
      api
        .randomItems(
          kind,
          need,
          keep.map((i) => i.id),
        )
        .then((picked) => {
          picksCache.set(kind, [...keep, ...picked]);
          setRedraw((n) => n + 1);
        }, console.error)
        .finally(() => picking.delete(kind));
    },
    [kind],
  );

  // 换一批：10 部全部重抽（不管现在显示几部）
  const reroll = useCallback(() => pick([], PICK_SIZE), [pick]);

  // 自动抽只在「不满 10 部」的时候：还没抽过、上次抽时库里还不到 10 部（扫描中 reloadKey 会变）。
  // 回首页、切换漫画 / 视频、切换 5 / 10 部都不会换内容 —— 要换就按「换一批」
  useEffect(() => {
    const have = picksCache.get(kind) ?? [];
    if (ready && have.length < PICK_SIZE) pick(have, PICK_SIZE - have.length);
  }, [ready, kind, pick, reloadKey]);

  if (total === 0) return null;
  const unit = kind === "manga" ? "本" : "部";
  return (
    <section className="mb-9">
      <div className="mb-4 flex flex-wrap items-center justify-between gap-3">
        <h2 className="text-lg font-bold">
          随机推荐{" "}
          <span className="text-[13px] font-normal text-ink-dim">
            从全部 {total} {unit}里随机抽取，没看过的优先
          </span>
        </h2>
        <div className="flex items-center gap-2">
          <Segmented
            label="随机推荐数量"
            options={[
              [5, "5 部"],
              [10, "10 部"],
            ]}
            value={count}
            onChange={(n) => setHome({ randomCount: n })}
          />
          <button
            type="button"
            onClick={reroll}
            className="flex h-10 items-center gap-1.5 rounded-lg bg-accent px-3.5 font-semibold text-white hover:brightness-110"
          >
            <RefreshCw className="size-4" aria-hidden="true" />
            换一批
          </button>
        </div>
      </div>
      <div className="grid grid-cols-5 gap-4">
        {items.map((item) => (
          <PickCard key={item.id} item={item} onOpen={() => onOpen(item)} />
        ))}
      </div>
    </section>
  );
}
