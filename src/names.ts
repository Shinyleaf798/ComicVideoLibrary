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
  group: "社团",
  parody: "作品",
  series: "系列",
  character: "角色",
  tag: "标签",
  actor: "演员",
  language: "语言",
  category: "分类",
  site: "来源网站",
};

/** 容易搞混的种类，标签页上多一行说明 */
export const KIND_HINT: Partial<Record<EntityKind, string>> = {
  author: "画的人（nhentai 的 artist）",
  group: "同人社团，例如 絵援隊（nhentai 的 group）",
  parody: "出自哪部动漫 / 游戏，例如 FGO、鬼灭之刃",
  series: "同一部作品分好几集，例如 富豪一族 1～6",
};

/**
 * 漫画、视频各自用得到的种类（详情页、编辑、筛选、标签页都按这个）。
 * 「语言」「分类」不用（用户决定，2026-12-10：只收中文作品，用不到）—— 数据库还认得这两种，只是界面不显示。
 */
export const KINDS_FOR: Record<Kind, EntityKind[]> = {
  manga: ["author", "group", "parody", "series", "character", "tag"],
  video: ["actor", "parody", "series", "tag"],
};

/** 标签管理页列出的种类（多了来源网站） */
export const TAG_PAGE_KINDS: Record<Kind, EntityKind[]> = {
  manga: [...KINDS_FOR.manga, "site"],
  video: [...KINDS_FOR.video, "site"],
};

/** 作品大标题先用哪个语言（选的那个没有就照显示顺序往下找） */
export type TitleLang = "ja-Latn" | "ja" | "zh";
/** 完整 = 照网站（带 [社团 (作者)]、[中国翻訳]）；简短 = 只留作品名 */
export type TitleStyle = "full" | "short";

export interface NamePrefs {
  order: Lang[];
  titleLang: TitleLang;
  titleStyle: TitleStyle;
}
export const DEFAULT_NAMES: NamePrefs = { order: ["zh", "ja", "ja-Latn", "en"], titleLang: "ja-Latn", titleStyle: "full" };

/** 作品标题的设置（后端 catalog::title_prefs 读同一个 `names`） */
export function useTitlePrefs(): [Pick<NamePrefs, "titleLang" | "titleStyle">, (patch: Partial<NamePrefs>) => void] {
  const [prefs, setPrefs] = useSetting<NamePrefs>("names", DEFAULT_NAMES);
  return [{ titleLang: prefs.titleLang, titleStyle: prefs.titleStyle }, setPrefs];
}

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

/** 搜索框里的筛选写法：`作者:某人  作品:FGO  -标签:全彩`（前面加 - 是排除） */
export const SYNTAX_KINDS: Record<string, EntityKind> = {
  作者: "author",
  社团: "group",
  作品: "parody",
  系列: "series",
  角色: "character",
  标签: "tag",
  演员: "actor",
};

/** 一个条件写成文字：名称里有空格就加引号（`角色:"角色 A"`） */
export function conditionText(entity: Entity, order: Lang[], exclude = false): string {
  const name = displayName(entity, order);
  const quoted = /\s/.test(name) ? `"${name}"` : name;
  return `${exclude ? "-" : ""}${KIND_LABEL[entity.kind]}:${quoted}`;
}

/** 拆开搜索框的筛选写法；不是这种写法回传 null */
export function parseConditions(text: string): { kind: EntityKind; value: string; exclude: boolean }[] | null {
  const re = /(-?)([^\s:：]+)[:：](?:"([^"]+)"|(\S+))/g;
  const out: { kind: EntityKind; value: string; exclude: boolean }[] = [];
  let rest = text;
  for (const m of text.matchAll(re)) {
    const kind = SYNTAX_KINDS[m[2] ?? ""];
    if (!kind) return null;
    out.push({ kind, value: (m[3] ?? m[4] ?? "").trim(), exclude: m[1] === "-" });
    rest = rest.replace(m[0], "");
  }
  // 还剩别的字（不是条件写法）就当普通搜索
  return out.length > 0 && rest.trim() === "" ? out : null;
}
