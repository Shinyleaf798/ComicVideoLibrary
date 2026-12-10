import { useEffect, useState } from "react";
import { ArrowRight, Ban, Loader2 } from "lucide-react";
import { api, errorText, type EntityKind, type Proposal, type ProposedEntity } from "../api";
import { skipTagForever, useFetchPrefs } from "../fetchPrefs";
import { KIND_LABEL, LANG_LABEL, displayName, useNameOrder } from "../names";
import Modal from "./Modal";

/** 每一行的选择：勾不勾、新建时的中文名 */
interface Choice {
  checked: boolean;
  zh: string;
}

/**
 * 按编号抓取资料（设计稿 FetchMeta.dc.html）：「现在 vs 抓到的」逐项勾选。
 * - 冲突的（现在已经有、而且不一样）默认不勾，不会直接覆盖
 * - 新的标签可以当场改中文名（预设是对照表的）
 * - 不想要的 tag 可以「以后都跳过」（加进设置里的跳过清单）
 */
export default function FetchDialog(props: { itemId: number; onClose: () => void; onApplied: (changed: number) => void }): React.JSX.Element {
  const { itemId, onClose, onApplied } = props;
  const [proposal, setProposal] = useState<Proposal | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [titleChecks, setTitleChecks] = useState<boolean[]>([]);
  const [choices, setChoices] = useState<Choice[]>([]);
  const [showSkipped, setShowSkipped] = useState(false);
  const [saving, setSaving] = useState(false);
  const [prefs, updatePrefs] = useFetchPrefs();
  const [order] = useNameOrder();

  useEffect(() => {
    api.fetchProposal(itemId).then(
      (p) => {
        setProposal(p);
        setTitleChecks(p.titles.map((t) => t.checked));
        setChoices(p.entities.map((e) => ({ checked: e.checked, zh: e.zh ?? "" })));
      },
      (e: unknown) => setError(errorText(e)),
    );
  }, [itemId]);

  const setChoice = (i: number, patch: Partial<Choice>): void =>
    setChoices((list) => list.map((c, j) => (j === i ? { ...c, ...patch } : c)));

  const apply = async (): Promise<void> => {
    if (!proposal) return;
    setSaving(true);
    try {
      const changed = await api.applyFetch(itemId, {
        titles: proposal.titles.filter((_, i) => titleChecks[i]).map((t) => ({ lang: t.lang, value: t.fetched, isAuto: false })),
        entities: proposal.entities
          .map((e, i) => ({ e, c: choices[i] }))
          .filter(({ e, c }) => c?.checked && !e.linked)
          .map(({ e, c }) => ({ kind: e.kind, name: e.name, zh: c?.zh || null, entityId: e.existing?.id ?? null })),
      });
      onApplied(changed);
    } catch (e) {
      setError(errorText(e));
      setSaving(false);
    }
  };

  const row = (e: ProposedEntity, i: number): React.JSX.Element => {
    const c = choices[i];
    if (!c) return <></>;
    return (
      <li key={`${e.kind}-${e.name}`} className={`flex items-center gap-2.5 rounded-md px-2 py-1 text-[13px] ${e.linked ? "opacity-50" : ""}`}>
        <input
          type="checkbox"
          disabled={e.linked}
          checked={e.linked || c.checked}
          onChange={() => setChoice(i, { checked: !c.checked })}
          aria-label={`采用 ${e.name}`}
          className="accent-accent"
        />
        <span className="w-44 shrink-0 truncate" title={e.name}>
          {e.name}
          {e.nhType === "group" && <span className="ml-1 text-[11px] text-ink-dim">（社团）</span>}
        </span>
        <ArrowRight className="size-3 shrink-0 text-ink-dim" aria-hidden="true" />
        {e.linked ? (
          <span className="text-ink-dim">已经有了</span>
        ) : e.existing ? (
          <span>
            用现有的「{displayName(e.existing, order)}」<span className="text-xs text-ink-dim">（{e.existing.itemCount} 部）</span>
          </span>
        ) : (
          <span className="flex min-w-0 flex-1 items-center gap-1.5">
            <span className="shrink-0 text-xs text-online">新建</span>
            <input
              value={c.zh}
              onChange={(ev) => setChoice(i, { zh: ev.target.value })}
              placeholder="中文名（可以不填）"
              aria-label={`${e.name} 的中文名`}
              className="h-7 min-w-0 flex-1 rounded border border-border bg-control px-2 text-[13px] outline-none focus:border-accent"
            />
          </span>
        )}
        {e.kind === "tag" && !e.linked && (
          <button
            type="button"
            onClick={() => {
              skipTagForever(prefs, updatePrefs, e.name);
              setChoice(i, { checked: false });
            }}
            title="加进跳过清单，以后抓到也不要（设置里可以改回来）"
            className="ml-auto flex shrink-0 items-center gap-1 text-[11px] text-ink-dim hover:text-accent-hover"
          >
            <Ban className="size-3" aria-hidden="true" />
            以后都跳过
          </button>
        )}
      </li>
    );
  };

  const groups: EntityKind[] = ["author", "parody", "character", "tag"];
  const skippedCount = proposal?.entities.filter((e) => e.skipped).length ?? 0;
  const skipList = prefs?.skipTags.map((t) => t.toLowerCase()) ?? [];

  return (
    <Modal label="按编号抓取资料" onClose={onClose} maxWidth="max-w-3xl">
      <div className="overflow-y-auto p-6">
        <h2 className="mb-1 text-lg font-bold">按编号抓取资料</h2>
        <p className="mb-4 text-[13px] text-ink-dim">
          {proposal ? `nhentai #${proposal.galleryId} · ${proposal.pages ?? "?"} 页 · ` : ""}
          勾的才会写进来；已经有、但不一样的默认不勾，不会直接覆盖。
        </p>

        {error && <p className="mb-4 rounded-lg bg-selected px-3 py-2 text-[13px] text-accent-hover">{error}</p>}
        {!proposal && !error && (
          <p className="flex items-center gap-2 py-10 text-ink-dim">
            <Loader2 className="size-4 animate-spin" aria-hidden="true" />
            正在从 nhentai 抓（每次请求至少间隔 {prefs?.interval ?? 3} 秒）…
          </p>
        )}

        {proposal && (
          <>
            <h3 className="mb-1.5 text-[13px] font-semibold text-ink-dim">标题</h3>
            {proposal.titles.length === 0 ? (
              <p className="mb-4 text-[13px] text-ink-dim">和现在一样，不用改</p>
            ) : (
              <ul className="mb-5 flex flex-col gap-1">
                {proposal.titles.map((t, i) => (
                  <li key={t.lang} className="flex items-start gap-2.5 text-[13px]">
                    <input
                      type="checkbox"
                      checked={titleChecks[i] ?? false}
                      onChange={() => setTitleChecks((l) => l.map((v, j) => (j === i ? !v : v)))}
                      aria-label={`采用${LANG_LABEL[t.lang]}标题`}
                      className="mt-1 accent-accent"
                    />
                    <span className="w-12 shrink-0 text-ink-dim">{LANG_LABEL[t.lang]}</span>
                    <span className="min-w-0 flex-1">
                      {t.current && (
                        <span className="block text-xs text-ink-dim line-through">现在：{t.current}</span>
                      )}
                      <span className="break-all">{t.fetched}</span>
                      {t.current && !t.checked && <span className="ml-2 text-[11px] text-marker">（冲突，默认不覆盖）</span>}
                    </span>
                  </li>
                ))}
              </ul>
            )}

            {groups.map((k) => {
              const rows = proposal.entities.map((e, i) => ({ e, i })).filter(({ e }) => e.kind === k && !e.skipped);
              if (rows.length === 0) return null;
              return (
                <section key={k} className="mb-4">
                  <h3 className="mb-1 text-[13px] font-semibold text-ink-dim">{KIND_LABEL[k]}</h3>
                  <ul className="flex flex-col">{rows.map(({ e, i }) => row(e, i))}</ul>
                </section>
              );
            })}

            {skippedCount > 0 && (
              <section className="mb-2">
                <button type="button" onClick={() => setShowSkipped((v) => !v)} className="text-[13px] text-ink-dim underline hover:text-ink">
                  {showSkipped ? "收起" : "看看"}跳过清单里的 {skippedCount} 个
                </button>
                {showSkipped && (
                  <ul className="mt-1 flex flex-col">
                    {proposal.entities.map((e, i) => (e.skipped ? row(e, i) : null))}
                  </ul>
                )}
              </section>
            )}
            {skipList.length > 0 && <p className="text-[11px] text-ink-dim">跳过清单在「设置」→ 资料抓取里可以改。</p>}

            <div className="mt-5 flex justify-end gap-2">
              <button type="button" onClick={onClose} className="h-9 rounded-lg border border-border px-4 text-[13px] hover:bg-control">
                取消
              </button>
              <button
                type="button"
                disabled={saving}
                onClick={() => void apply()}
                className="h-9 rounded-lg bg-accent px-4 text-[13px] font-semibold text-white disabled:opacity-40"
              >
                写进来
              </button>
            </div>
          </>
        )}
      </div>
    </Modal>
  );
}
