import { useCallback, useEffect, useMemo, useState } from "react";
import { Plus, Sparkles, Trash2, X } from "lucide-react";
import { api, errorText, type Entity, type EntityKind, type EntityName, type Kind, type Lang, type NameInput } from "../api";
import { KIND_HINT, KIND_LABEL, LANG_LABEL, TAG_PAGE_KINDS, displayName, useNameOrder } from "../names";
import Modal from "./Modal";
import Segmented from "./Segmented";

/** 表格的语言栏位（固定这样排，和设计稿一样） */
const COLUMNS: Lang[] = ["zh", "ja", "en", "ja-Latn"];
const UNIT: Partial<Record<EntityKind, string>> = { author: "位", actor: "位", character: "个" };

/**
 * 标签管理页（设计稿 Tags.dc.html）：
 * - 上面切换漫画 / 视频：两边的标签完全分开（同名也是两个），左边按种类分，带数量
 * - 表格：四种语言名称（没填的标出来）、别名、作品数
 * - 勾两个以上 → 合并成一个（作品和名称都搬过去，名称重复的变成别名）
 * - 补全罗马字：有日文名的，罗马字空着或是自动生成的，全部重新生成
 */
export default function TagsPage(props: {
  /** 一开始看哪一边（跟着顶栏现在是漫画还是视频） */
  scope: Kind;
  onScope: (scope: Kind) => void;
  /** 点作品数：按这个标签筛选 */
  onOpenEntity: (entity: Entity) => void;
}): React.JSX.Element {
  const { scope, onScope, onOpenEntity } = props;
  const [all, setAll] = useState<Entity[] | null>(null);
  const kinds = TAG_PAGE_KINDS[scope];
  const [kind, setKind] = useState<EntityKind>(kinds[0] ?? "tag");
  const [filter, setFilter] = useState("");
  const [selected, setSelected] = useState<number[]>([]);
  const [editing, setEditing] = useState<Entity | "new" | null>(null);
  const [merging, setMerging] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [order] = useNameOrder();

  /** 「可能是同一个」：中文的（从文件夹来的）和英文的（从网站抓来的）作品完全重叠 */
  const [suggestions, setSuggestions] = useState<{ keep: Entity; merge: Entity; shared: number }[]>([]);
  /** 按了「不是」的（这次打开期间不再显示） */
  const [dismissed, setDismissed] = useState<Set<string>>(new Set());

  const load = useCallback(() => {
    api.listEntities(scope).then(setAll, (e: unknown) => setError(errorText(e)));
    api.mergeSuggestions(scope).then(setSuggestions, console.error);
  }, [scope]);
  useEffect(load, [load]);
  useEffect(() => setSelected([]), [kind, scope]);
  // 换到另一边时，那一边没有这个种类（例如视频没有「作者」）就换成第一个
  useEffect(() => {
    if (!kinds.includes(kind)) setKind(kinds[0] ?? "tag");
  }, [kinds, kind]);

  const counts = useMemo(() => {
    const map = new Map<EntityKind, number>();
    for (const e of all ?? []) map.set(e.kind, (map.get(e.kind) ?? 0) + 1);
    return map;
  }, [all]);

  const rows = useMemo(() => {
    const needle = filter.trim().toLowerCase();
    return (all ?? [])
      .filter((e) => e.kind === kind)
      .filter((e) => !needle || e.names.some((n) => n.value.toLowerCase().includes(needle)));
  }, [all, kind, filter]);

  const run = async (action: () => Promise<unknown>, done?: string): Promise<void> => {
    setError(null);
    try {
      await action();
      if (done) setNotice(done);
      load();
    } catch (e) {
      setError(errorText(e));
    }
  };

  const toggle = (id: number): void =>
    setSelected((list) => (list.includes(id) ? list.filter((x) => x !== id) : [...list, id]));

  const cell = (names: EntityName[], lang: Lang): React.JSX.Element => {
    const n = names.find((x) => !x.isAlias && x.lang === lang);
    if (!n) return <span className="text-ink-dim/50 italic">（未填）</span>;
    return (
      <span>
        {n.value}
        {n.isAuto && <span className="ml-1.5 text-[11px] text-ink-dim">自动</span>}
      </span>
    );
  };

  const selectedEntities = rows.filter((e) => selected.includes(e.id));
  const unit = UNIT[kind] ?? "个";

  return (
    <main className="mx-auto flex max-w-[1200px] items-start gap-6 px-10 pt-7 pb-10">
      <aside className="sticky top-24 flex w-40 shrink-0 flex-col gap-1">
        <Segmented
          label="漫画还是视频的标签"
          options={[
            ["manga", "漫画"],
            ["video", "视频"],
          ]}
          value={scope}
          onChange={onScope}
          fill
          className="mb-2"
        />
        {kinds.map((k) => (
          <button
            key={k}
            type="button"
            onClick={() => setKind(k)}
            aria-current={kind === k ? "page" : undefined}
            className={`flex items-center justify-between rounded-lg px-3 py-2 text-left text-[13px] ${
              kind === k ? "bg-selected font-semibold text-ink" : "text-ink-dim hover:bg-panel hover:text-ink"
            }`}
          >
            {KIND_LABEL[k]}
            <span className="text-xs text-ink-dim">{counts.get(k) ?? 0}</span>
          </button>
        ))}
        <p className="mt-3 px-1 text-[11px] leading-relaxed text-ink-dim">漫画和视频的标签分开管理，同名也是两个不同的标签。</p>
      </aside>

      <section className="flex min-w-0 flex-1 flex-col gap-4">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <h1 className="text-[22px] font-bold">
            {scope === "manga" ? "漫画" : "视频"}的{KIND_LABEL[kind]}{" "}
            <span className="text-sm font-normal text-ink-dim">
              {counts.get(kind) ?? 0} {unit}
            </span>
            {KIND_HINT[kind] && <span className="block text-xs font-normal text-ink-dim">{KIND_HINT[kind]}</span>}
          </h1>
          <div className="flex flex-wrap items-center gap-2">
            <input
              type="search"
              value={filter}
              onChange={(e) => setFilter(e.target.value)}
              placeholder={`在${KIND_LABEL[kind]}里搜索`}
              aria-label={`在${KIND_LABEL[kind]}里搜索`}
              className="h-9 w-56 rounded-lg border border-border bg-control px-3 text-[13px] outline-none focus:border-accent"
            />
            <button
              type="button"
              onClick={() => void run(async () => setNotice(`补好了 ${await api.regenRomaji()} 个罗马字`))}
              title="有日文名的：罗马字空着或是自动生成的，全部重新生成（你改过的不会动）"
              className="flex h-9 items-center gap-1.5 rounded-lg border border-border px-3 text-[13px] hover:bg-control"
            >
              <Sparkles className="size-3.5" aria-hidden="true" />
              补全罗马字
            </button>
            <button
              type="button"
              onClick={() => setEditing("new")}
              className="flex h-9 items-center gap-1.5 rounded-lg bg-accent px-3 text-[13px] font-semibold text-white hover:brightness-110"
            >
              <Plus className="size-3.5" aria-hidden="true" />
              新建{KIND_LABEL[kind]}
            </button>
          </div>
        </div>

        {notice && (
          <p className="flex items-center justify-between rounded-lg bg-[#16261b] px-3 py-2 text-[13px] text-online">
            {notice}
            <button type="button" onClick={() => setNotice(null)} aria-label="关闭" className="p-0.5">
              <X className="size-3.5" aria-hidden="true" />
            </button>
          </p>
        )}
        {error && <p className="rounded-lg bg-selected px-3 py-2 text-[13px] text-accent-hover">{error}</p>}

        {(() => {
          const shown = suggestions.filter((x) => !dismissed.has(`${x.keep.id}-${x.merge.id}`));
          if (shown.length === 0) return null;
          return (
            <section className="rounded-lg border border-[#5c4a1f] bg-[#2a2314] px-4 py-3 text-[13px]">
              <div className="mb-2 font-semibold text-marker">可能是同一个（{shown.length} 组）</div>
              <p className="mb-2 text-xs text-ink-dim">
                中文的和英文的，作品完全重叠（多半是从文件夹来的和从网站抓来的）。合并后英文名会留着，搜英文照样找得到。
              </p>
              <ul className="flex flex-col gap-1.5">
                {shown.map((x) => (
                  <li key={`${x.keep.id}-${x.merge.id}`} className="flex flex-wrap items-center gap-2">
                    <span className="rounded bg-control px-1.5 py-0.5 text-[11px] text-ink-dim">{KIND_LABEL[x.keep.kind]}</span>
                    <span className="font-semibold">「{displayName(x.keep, order)}」</span>
                    <span className="text-ink-dim">{x.keep.itemCount} 部</span>
                    <span className="text-ink-dim">←</span>
                    <span>「{displayName(x.merge, order)}」</span>
                    <span className="text-ink-dim">
                      {x.merge.itemCount} 部 · 共同 {x.shared} 部
                    </span>
                    <span className="flex-1" />
                    <button
                      type="button"
                      onClick={() =>
                        void run(
                          () => api.mergeEntities(x.keep.id, [x.merge.id]),
                          `已经把「${displayName(x.merge, order)}」并进「${displayName(x.keep, order)}」`,
                        )
                      }
                      className="h-7 rounded-md bg-accent px-3 text-xs font-semibold text-white hover:brightness-110"
                    >
                      合并
                    </button>
                    <button
                      type="button"
                      onClick={() => setDismissed((d) => new Set(d).add(`${x.keep.id}-${x.merge.id}`))}
                      className="h-7 rounded-md border border-border px-3 text-xs hover:bg-control"
                    >
                      不是
                    </button>
                  </li>
                ))}
              </ul>
            </section>
          );
        })()}

        {selected.length >= 2 && (
          <div className="flex flex-wrap items-center gap-3 rounded-lg border border-[#5c2a36] bg-[#3d1f27] px-4 py-2.5 text-[13px]">
            <span className="flex-1">
              已选 {selected.length} {unit}：{selectedEntities.map((e) => `「${displayName(e, order)}」`).join("和")}
            </span>
            <button
              type="button"
              onClick={() => setMerging(true)}
              className="h-8 rounded-md bg-accent px-3 font-semibold text-white hover:brightness-110"
            >
              合并成一{unit}
            </button>
            <button type="button" onClick={() => setSelected([])} className="h-8 rounded-md border border-border px-3 hover:bg-control">
              取消选择
            </button>
          </div>
        )}

        {!all ? (
          <p className="text-ink-dim">载入中…</p>
        ) : rows.length === 0 ? (
          <p className="py-10 text-center text-ink-dim">
            {filter ? "没有对得上的。" : `还没有${KIND_LABEL[kind]}。可以在作品详情页加，或到设置页「从文件夹名生成标签」。`}
          </p>
        ) : (
          <div className="overflow-hidden rounded-lg border border-control">
            <table className="w-full text-[13px]">
              <thead className="bg-panel text-left text-xs text-ink-dim">
                <tr>
                  <th className="w-10 px-3 py-2" />
                  {COLUMNS.map((lang) => (
                    <th key={lang} scope="col" className="px-3 py-2 font-normal">
                      {LANG_LABEL[lang]}
                    </th>
                  ))}
                  <th scope="col" className="px-3 py-2 font-normal">
                    别名
                  </th>
                  <th scope="col" className="w-16 px-3 py-2 text-right font-normal">
                    作品
                  </th>
                  <th className="w-28 px-3 py-2" />
                </tr>
              </thead>
              <tbody className="divide-y divide-control">
                {rows.map((e) => (
                  <tr key={e.id} className={selected.includes(e.id) ? "bg-selected/40" : "hover:bg-panel"}>
                    <td className="px-3 py-2">
                      <input
                        type="checkbox"
                        checked={selected.includes(e.id)}
                        onChange={() => toggle(e.id)}
                        aria-label={`选择 ${displayName(e, order)}`}
                        className="accent-accent"
                      />
                    </td>
                    {COLUMNS.map((lang) => (
                      <td key={lang} className="px-3 py-2 break-all">
                        {cell(e.names, lang)}
                      </td>
                    ))}
                    <td className="px-3 py-2 text-xs text-ink-dim">
                      {e.names
                        .filter((n) => n.isAlias)
                        .map((n) => n.value)
                        .join("、")}
                    </td>
                    <td className="px-3 py-2 text-right">
                      <button
                        type="button"
                        onClick={() => onOpenEntity(e)}
                        title="看这些作品"
                        className="text-accent hover:text-accent-hover"
                      >
                        {e.itemCount}
                      </button>
                    </td>
                    <td className="px-3 py-2 text-right whitespace-nowrap">
                      <button type="button" onClick={() => setEditing(e)} className="mr-3 text-accent hover:text-accent-hover">
                        编辑
                      </button>
                      <button
                        type="button"
                        onClick={() => {
                          const name = displayName(e, order);
                          if (window.confirm(`删除「${name}」？会从 ${e.itemCount} 部作品上拿掉（作品和文件本身不受影响）。`)) {
                            void run(() => api.deleteEntity(e.id), `已删除「${name}」`);
                          }
                        }}
                        aria-label={`删除 ${displayName(e, order)}`}
                        className="align-middle text-ink-dim hover:text-accent-hover"
                      >
                        <Trash2 className="inline size-3.5" aria-hidden="true" />
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>

      {editing && (
        <NameEditor
          kind={kind}
          entity={editing === "new" ? null : editing}
          onClose={() => setEditing(null)}
          onSave={async (names) => {
            if (editing === "new") await api.createEntity(scope, kind, names);
            else await api.saveEntityNames(editing.id, names);
            setEditing(null);
            load();
          }}
        />
      )}
      {merging && (
        <MergeDialog
          entities={selectedEntities}
          onClose={() => setMerging(false)}
          onMerge={(target) =>
            run(async () => {
              await api.mergeEntities(
                target.id,
                selected.filter((id) => id !== target.id),
              );
              setMerging(false);
              setSelected([]);
            }, `已经合并成「${displayName(target, order)}」`)
          }
        />
      )}
    </main>
  );
}

/** 编辑（或新建）一个标签的名称：四种语言 + 别名 */
function NameEditor(props: {
  kind: EntityKind;
  entity: Entity | null;
  onClose: () => void;
  onSave: (names: NameInput[]) => Promise<void>;
}): React.JSX.Element {
  const { kind, entity, onClose, onSave } = props;
  const main = (lang: Lang): EntityName | undefined => entity?.names.find((n) => !n.isAlias && n.lang === lang);
  const [values, setValues] = useState<Record<Lang, string>>(() => ({
    zh: main("zh")?.value ?? "",
    ja: main("ja")?.value ?? "",
    en: main("en")?.value ?? "",
    "ja-Latn": main("ja-Latn")?.value ?? "",
  }));
  const autoRomaji = main("ja-Latn")?.isAuto ?? false;
  const [romajiTouched, setRomajiTouched] = useState(false);
  const [aliases, setAliases] = useState<string[]>(() => entity?.names.filter((n) => n.isAlias).map((n) => n.value) ?? []);
  const [aliasText, setAliasText] = useState("");
  const [error, setError] = useState<string | null>(null);

  const save = async (): Promise<void> => {
    const names: NameInput[] = [
      ...COLUMNS.map((lang) => ({
        lang,
        value: values[lang],
        isAlias: false,
        isAuto: lang === "ja-Latn" && autoRomaji && !romajiTouched,
      })),
      ...aliases.map((value) => ({ lang: null, value, isAlias: true, isAuto: false })),
    ].filter((n) => n.value.trim());
    if (names.length === 0) return setError("至少要填一个名称");
    try {
      await onSave(names);
    } catch (e) {
      setError(errorText(e));
    }
  };

  const input = "h-9 w-full rounded-md border border-border bg-control px-2.5 text-[13px] outline-none focus:border-accent";
  return (
    <Modal label={entity ? "编辑名称" : `新建${KIND_LABEL[kind]}`} onClose={onClose} maxWidth="max-w-lg">
      <div className="overflow-y-auto p-6">
        <h2 className="mb-4 text-lg font-bold">{entity ? `编辑${KIND_LABEL[kind]}` : `新建${KIND_LABEL[kind]}`}</h2>
        <div className="grid grid-cols-[56px_1fr] items-center gap-x-3 gap-y-2.5">
          {COLUMNS.map((lang) => (
            <div key={lang} className="contents">
              <label htmlFor={`name-${lang}`} className="text-[13px] text-ink-dim">
                {LANG_LABEL[lang]}
              </label>
              <div className="flex items-center gap-2">
                <input
                  id={`name-${lang}`}
                  value={values[lang]}
                  onChange={(e) => {
                    setValues((old) => ({ ...old, [lang]: e.target.value }));
                    if (lang === "ja-Latn") setRomajiTouched(true);
                  }}
                  placeholder={lang === "ja-Latn" ? "留空 = 按日文名自动生成" : ""}
                  className={input}
                />
                {lang === "ja-Latn" && autoRomaji && !romajiTouched && (
                  <span className="shrink-0 text-[11px] text-ink-dim">自动生成</span>
                )}
              </div>
            </div>
          ))}
          <span className="self-start pt-2 text-[13px] text-ink-dim">别名</span>
          <div className="flex flex-col gap-2">
            <div className="flex flex-wrap gap-1.5">
              {aliases.map((a) => (
                <span key={a} className="flex items-center gap-1 rounded-md bg-control py-0.5 pr-1 pl-2 text-[13px]">
                  {a}
                  <button
                    type="button"
                    onClick={() => setAliases((list) => list.filter((x) => x !== a))}
                    aria-label={`拿掉别名 ${a}`}
                    className="rounded p-0.5 text-ink-dim hover:bg-border"
                  >
                    <X className="size-3" aria-hidden="true" />
                  </button>
                </span>
              ))}
            </div>
            <input
              value={aliasText}
              onChange={(e) => setAliasText(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter" && aliasText.trim()) {
                  e.preventDefault();
                  setAliases((list) => (list.includes(aliasText.trim()) ? list : [...list, aliasText.trim()]));
                  setAliasText("");
                }
              }}
              placeholder="打别名后按 Enter（简称、旧名、其他拼法…）"
              className={input}
            />
          </div>
        </div>
        {error && <p className="mt-3 text-[13px] text-accent-hover">{error}</p>}
        <div className="mt-5 flex justify-end gap-2">
          <button type="button" onClick={onClose} className="h-9 rounded-lg border border-border px-4 text-[13px] hover:bg-control">
            取消
          </button>
          <button type="button" onClick={() => void save()} className="h-9 rounded-lg bg-accent px-4 text-[13px] font-semibold text-white">
            保存
          </button>
        </div>
      </div>
    </Modal>
  );
}

/** 合并：选要留下哪一个，其他的作品和名称都搬过去 */
function MergeDialog(props: { entities: Entity[]; onClose: () => void; onMerge: (target: Entity) => void }): React.JSX.Element {
  const { entities, onClose, onMerge } = props;
  const [order] = useNameOrder();
  // 默认留作品最多的那个
  const [targetId, setTargetId] = useState(() => [...entities].sort((a, b) => b.itemCount - a.itemCount)[0]?.id ?? 0);
  const target = entities.find((e) => e.id === targetId);
  return (
    <Modal label="合并" onClose={onClose} maxWidth="max-w-lg">
      <div className="overflow-y-auto p-6">
        <h2 className="mb-2 text-lg font-bold">合并成一个</h2>
        <p className="mb-4 text-[13px] text-ink-dim">
          选要留下的那一个。其他的作品都会改用它，名称也搬过去（同语言已经有的变成别名，不会丢）。
        </p>
        <div className="flex flex-col gap-1.5">
          {entities.map((e) => (
            <label key={e.id} className="flex cursor-pointer items-center gap-3 rounded-lg border border-control px-3 py-2 hover:bg-control">
              <input type="radio" name="target" checked={targetId === e.id} onChange={() => setTargetId(e.id)} className="accent-accent" />
              <span className="flex-1">{displayName(e, order)}</span>
              <span className="text-xs text-ink-dim">{e.itemCount} 部</span>
            </label>
          ))}
        </div>
        <div className="mt-5 flex justify-end gap-2">
          <button type="button" onClick={onClose} className="h-9 rounded-lg border border-border px-4 text-[13px] hover:bg-control">
            取消
          </button>
          <button
            type="button"
            disabled={!target}
            onClick={() => target && onMerge(target)}
            className="h-9 rounded-lg bg-accent px-4 text-[13px] font-semibold text-white disabled:opacity-40"
          >
            合并
          </button>
        </div>
      </div>
    </Modal>
  );
}
