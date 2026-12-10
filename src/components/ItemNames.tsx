import { useCallback, useEffect, useState } from "react";
import { Check, Pencil } from "lucide-react";
import { api, errorText, type Entity, type FilterQuery, type Kind, type Title } from "../api";
import { KINDS_FOR, KIND_LABEL, LANG_SHORT, displayName, secondaryName, useNameOrder } from "../names";
import EditNamesDialog from "./EditNamesDialog";

/**
 * 详情页的「名称和标签」区块（漫画、视频共用；设计稿 MangaDetail / VideoDetail）：
 * - 四语言标题，各一行（罗马字标「自动生成 · 可修改」）
 * - 作者 / 系列 / 角色 / 标签……按种类分组，每个标签带作品数，旁边小字是另一种语言的名称
 * - 点标签 = 选取（打勾）；选了几个之后「同时搜索这 N 个条件」打开多条件筛选（设计稿的做法）
 * - 「编辑标签和名称」打开编辑窗口
 */
export default function ItemNames(props: {
  itemId: number;
  kind: Kind;
  /** 「同时搜索这 N 个条件」：打开多条件筛选 */
  onFilter: (query: FilterQuery) => void;
  /** 标题改了，外面的大标题要跟着变 */
  onTitlesChanged: () => void;
  /** 外面改了资料（例如按编号抓取）就变一下，这里重新载入 */
  version?: number;
}): React.JSX.Element {
  const { itemId, kind, onFilter, onTitlesChanged, version = 0 } = props;
  /** 选取的条件（标签 id） */
  const [picked, setPicked] = useState<number[]>([]);
  const toggle = (id: number): void => setPicked((list) => (list.includes(id) ? list.filter((x) => x !== id) : [...list, id]));
  const [titles, setTitles] = useState<Title[]>([]);
  const [entities, setEntities] = useState<Entity[]>([]);
  const [editing, setEditing] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [order] = useNameOrder();

  const load = useCallback(() => {
    api.itemTitles(itemId).then(setTitles, (e: unknown) => setError(errorText(e)));
    api.itemEntities(itemId).then(setEntities, (e: unknown) => setError(errorText(e)));
  }, [itemId]);
  useEffect(load, [load, version]);

  // 按显示顺序列标题
  const shownTitles = order.map((lang) => titles.find((t) => t.lang === lang)).filter((t): t is Title => !!t);
  const groups = KINDS_FOR[kind]
    .map((k) => ({ kind: k, list: entities.filter((e) => e.kind === k) }))
    .filter((g) => g.list.length > 0);

  return (
    <section className="flex flex-col gap-3">
      {shownTitles.length > 0 && (
        <div className="flex flex-col gap-1 text-[13px]">
          {shownTitles.map((t) => (
            <div key={t.lang} className="flex items-baseline gap-2">
              <span className="w-5 shrink-0 rounded bg-control text-center text-[11px] text-ink-dim">{LANG_SHORT[t.lang]}</span>
              <span className="break-words">{t.value}</span>
              {t.isAuto && <span className="shrink-0 text-[11px] text-ink-dim">自动生成 · 可修改</span>}
            </div>
          ))}
        </div>
      )}

      {groups.length === 0 ? (
        <p className="rounded-lg border border-dashed border-border px-4 py-3 text-[13px] text-ink-dim">
          还没有作者、标签。点「编辑标签和名称」加，或到设置页「从文件夹名生成标签」。
        </p>
      ) : (
        <div className="flex flex-col gap-2">
          {groups.map((g) => (
            <div key={g.kind} className="flex items-start gap-3">
              <span className="w-10 shrink-0 pt-1 text-xs text-ink-dim">{KIND_LABEL[g.kind]}</span>
              <div className="flex flex-wrap gap-1.5">
                {g.list.map((e) => {
                  const name = displayName(e, order);
                  const other = secondaryName(e, order);
                  const on = picked.includes(e.id);
                  return (
                    <button
                      key={e.id}
                      type="button"
                      onClick={() => toggle(e.id)}
                      aria-pressed={on}
                      title={on ? "再点一次取消" : "选取这个条件"}
                      className={`flex items-center gap-1.5 rounded-md border px-2 py-1 text-[13px] ${
                        on ? "border-[#5c2a36] bg-[#3d1f27] text-accent-hover" : "border-border bg-control hover:border-accent"
                      }`}
                    >
                      {on && <Check className="size-3" aria-hidden="true" />}
                      {name}
                      {other && <span className="text-[11px] text-ink-dim">{other}</span>}
                      <span className="rounded bg-bg px-1 text-[11px] text-ink-dim">{e.itemCount}</span>
                    </button>
                  );
                })}
              </div>
            </div>
          ))}
        </div>
      )}

      {groups.length > 0 && (
        <div className="flex flex-wrap items-center gap-3 text-[13px]">
          <span className="text-ink-dim">
            {picked.length === 0 ? "点标签可以选取，再一起搜索" : `已选 ${picked.length} 个条件`}
          </span>
          {picked.length > 0 && (
            <>
              <button type="button" onClick={() => setPicked([])} className="text-ink-dim underline hover:text-ink">
                清除
              </button>
              <button
                type="button"
                onClick={() => onFilter({ kind, include: picked, exclude: [], mode: "all" })}
                className="font-semibold text-accent hover:text-accent-hover"
              >
                同时搜索这 {picked.length} 个条件 →
              </button>
            </>
          )}
        </div>
      )}

      <div>
        <button
          type="button"
          onClick={() => setEditing(true)}
          className="flex h-9 items-center gap-1.5 rounded-lg border border-border px-3 text-[13px] hover:bg-control"
        >
          <Pencil className="size-3.5" aria-hidden="true" />
          编辑标签和名称
        </button>
      </div>
      {error && <p className="text-[13px] text-accent-hover">{error}</p>}

      {editing && (
        <EditNamesDialog
          itemId={itemId}
          kind={kind}
          titles={titles}
          entities={entities}
          onClose={() => setEditing(false)}
          onChanged={(changedTitles) => {
            load();
            if (changedTitles) onTitlesChanged();
          }}
        />
      )}
    </section>
  );
}
