/**
 * 名称怎么显示（交接说明「显示语言顺序」）：一个名称有好几种语言时，按设置里的顺序挑第一个有的，
 * 排第一的没有就往下退。设置存在 `names`（后端 catalog.rs 也读同一个，作品标题在后端就挑好了）。
 */
import type { Entity, EntityKind, EntityName, Kind, Lang } from "./api";
import { useSetting } from "./settings";

export const LANGS: Lang[] = ["zh", "ja", "ja-Latn", "en"];

export const LANG_LABEL: Record<Lang, string> = { zh: "中文", ja: "日文", en: "英文", "ja-Latn": "罗马字" };
/** 一个字的简称（标题前面的小标签） */
export const LANG_SHORT: Record<Lang, string> = { zh: "中", ja: "日", en: "英", "ja-Latn": "罗" };

export const KIND_LABEL: Record<EntityKind, string> = {
  author: "作者",
  series: "系列",
  character: "角色",
  tag: "标签",
  actor: "演员",
  language: "语言",
  category: "分类",
  site: "来源网站",
};

/** 漫画、视频各自用得到的种类（详情页按这个顺序分组；来源在 M6 另外处理） */
export const KINDS_FOR: Record<Kind, EntityKind[]> = {
  manga: ["author", "series", "character", "tag", "language", "category"],
  video: ["actor", "series", "tag", "category"],
};

/** 标签管理页列出的种类（多了来源网站） */
export const TAG_PAGE_KINDS: Record<Kind, EntityKind[]> = {
  manga: [...KINDS_FOR.manga, "site"],
  video: [...KINDS_FOR.video, "site"],
};

export interface NamePrefs {
  order: Lang[];
}
export const DEFAULT_NAMES: NamePrefs = { order: ["zh", "ja", "ja-Latn", "en"] };

/** 现在的显示顺序（缺的语言照默认补在后面） */
export function useNameOrder(): [Lang[], (order: Lang[]) => void] {
  const [prefs, setPrefs] = useSetting<NamePrefs>("names", DEFAULT_NAMES);
  const order = [...prefs.order.filter((l) => LANGS.includes(l)), ...LANGS.filter((l) => !prefs.order.includes(l))];
  return [order, (next) => setPrefs({ order: next })];
}

/** 按显示顺序挑主要名称 */
export function primaryName(names: EntityName[], order: Lang[]): EntityName | undefined {
  for (const lang of order) {
    const hit = names.find((n) => !n.isAlias && n.lang === lang);
    if (hit) return hit;
  }
  return names[0];
}

export function displayName(entity: Entity, order: Lang[]): string {
  return primaryName(entity.names, order)?.value ?? "（没有名称）";
}

/** 主要名称以外的另一个名称（标签上小字显示，例如中文名旁边的罗马字） */
export function secondaryName(entity: Entity, order: Lang[]): string | null {
  const main = primaryName(entity.names, order);
  const other = order
    .map((lang) => entity.names.find((n) => !n.isAlias && n.lang === lang && n.id !== main?.id))
    .find(Boolean);
  return other?.value ?? null;
}
