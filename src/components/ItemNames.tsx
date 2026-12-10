import { useCallback, useEffect, useState } from "react";
import { Pencil } from "lucide-react";
import { api, errorText, type Entity, type Kind, type Title } from "../api";
import { KINDS_FOR, KIND_LABEL, LANG_SHORT, displayName, secondaryName, useNameOrder } from "../names";
import EditNamesDialog from "./EditNamesDialog";

/**
 * 详情页的「名称和标签」区块（漫画、视频共用；设计稿 MangaDetail / VideoDetail）：
 * - 四语言标题，各一行（罗马字标「自动生成 · 可修改」）
 * - 作者 / 系列 / 角色 / 标签……按种类分组，每个标签带作品数，旁边小字是另一种语言的名称
 * - 点标签 = 搜这个标签；「编辑标签和名称」打开编辑窗口
 */
export default function ItemNames(props: {
  itemId: number;
  kind: Kind;
  onSearch: (query: string) => void;
  /** 标题改了，外面的大标题要跟着变 */
  onTitlesChanged: () => void;
}): React.JSX.Element {
  const { itemId, kind, onSearch, onTitlesChanged } = props;
  const [titles, setTitles] = useState<Title[]>([]);
  const [entities, setEntities] = useState<Entity[]>([]);
  const [editing, setEditing] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [order] = useNameOrder();

  const load = useCallback(() => {
    api.itemTitles(itemId).then(setTitles, (e: unknown) => setError(errorText(e)));
    api.itemEntities(itemId).then(setEntities, (e: unknown) => setError(errorText(e)));
  }, [itemId]);
  useEffect(load, [load]);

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
                  return (
                    <button
                      key={e.id}
                      type="button"
                      onClick={() => onSearch(name)}
                      title={`搜「${name}」`}
                      className="flex items-center gap-1.5 rounded-md border border-border bg-control px-2 py-1 text-[13px] hover:border-accent"
                    >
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
