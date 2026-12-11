import { useEffect, useRef, useState } from "react";
import { Plus, RotateCcw, X } from "lucide-react";
import { api, errorText, type Entity, type EntityKind, type Kind, type Lang, type Title } from "../api";
import { KINDS_FOR, KIND_LABEL, LANG_LABEL, displayName, secondaryName, useNameOrder } from "../names";
import Modal from "./Modal";

/** 标题的输入顺序（和显示顺序无关，固定这样排方便填） */
const TITLE_LANGS: Lang[] = ["zh", "ja", "ja-Latn", "en"];

/** 新建标签时猜名称的语言：有假名 → 日文；只有汉字 → 中文；英文字母 → 人名当罗马字、其他当英文 */
export function guessLang(value: string, kind: EntityKind): Lang {
  if (/[ぁ-ゖァ-ヺ]/.test(value)) return "ja";
  if (/[一-鿿]/.test(value)) return "zh";
  return kind === "author" || kind === "group" || kind === "actor" || kind === "character" ? "ja-Latn" : "en";
}

/**
 * 编辑一部作品的标题（四语言）和标签（作者、系列……）。
 * - 标签：加 / 拿掉**马上生效**
 * - 标题：按「保存标题」才存；罗马字留空或没改过 = 按日文标题自动生成
 */
export default function EditNamesDialog(props: {
  itemId: number;
  kind: Kind;
  titles: Title[];
  entities: Entity[];
  onClose: () => void;
  /** 改了东西（true = 标题也改了） */
  onChanged: (titlesChanged: boolean) => void;
}): React.JSX.Element {
  const { itemId, kind, onClose, onChanged } = props;
  const [entities, setEntities] = useState(props.entities);
  const [titles, setTitles] = useState<Record<Lang, string>>(() => {
    const map = { zh: "", ja: "", en: "", "ja-Latn": "" } as Record<Lang, string>;
    for (const t of props.titles) map[t.lang] = t.value;
    return map;
  });
  const autoRomaji = props.titles.find((t) => t.lang === "ja-Latn")?.isAuto ?? false;
  const [romajiTouched, setRomajiTouched] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState<string | null>(null);

  const saveTitles = async (): Promise<void> => {
    setError(null);
    try {
      const list: Title[] = TITLE_LANGS.map((lang) => ({
        lang,
        value: titles[lang],
        // 罗马字没动过（还是自动生成的那个）→ 告诉后端按日文重新生成
        isAuto: lang === "ja-Latn" && autoRomaji && !romajiTouched,
      }));
      const after = await api.saveItemTitles(itemId, list);
      const romaji = after.find((t) => t.lang === "ja-Latn");
      setTitles((old) => ({ ...old, "ja-Latn": romaji?.value ?? "" }));
      setSaved("标题已保存" + (romaji?.isAuto ? "（罗马字是自动生成的）" : ""));
      onChanged(true);
    } catch (e) {
      setError(errorText(e));
    }
  };

  const unlink = async (entity: Entity): Promise<void> => {
    try {
      await api.linkEntity(itemId, entity.id, false);
      setEntities((list) => list.filter((e) => e.id !== entity.id));
      onChanged(false);
    } catch (e) {
      setError(errorText(e));
    }
  };

  const link = async (entity: Entity): Promise<void> => {
    try {
      await api.linkEntity(itemId, entity.id, true);
      setEntities((list) => (list.some((e) => e.id === entity.id) ? list : [...list, { ...entity, itemCount: entity.itemCount + 1 }]));
      onChanged(false);
    } catch (e) {
      setError(errorText(e));
    }
  };

  const input = "h-9 w-full rounded-md border border-border bg-control px-2.5 text-[13px] outline-none focus:border-accent";
  return (
    <Modal label="编辑标签和名称" onClose={onClose} maxWidth="max-w-3xl">
      <div className="overflow-y-auto p-6">
        <h2 className="mb-4 text-lg font-bold">编辑标签和名称</h2>

        <h3 className="mb-2 text-[13px] font-semibold text-ink-dim">标题（四种语言，没有的留空）</h3>
        <div className="grid grid-cols-[64px_1fr] items-center gap-x-3 gap-y-2">
          {TITLE_LANGS.map((lang) => (
            <div key={lang} className="contents">
              <label htmlFor={`title-${lang}`} className="text-[13px] text-ink-dim">
                {LANG_LABEL[lang]}
              </label>
              <div className="flex items-center gap-2">
                <input
                  id={`title-${lang}`}
                  value={titles[lang]}
                  onChange={(e) => {
                    setTitles((old) => ({ ...old, [lang]: e.target.value }));
                    if (lang === "ja-Latn") setRomajiTouched(true);
                  }}
                  placeholder={lang === "ja-Latn" ? "留空 = 按日文标题自动生成" : ""}
                  className={input}
                />
                {lang === "ja-Latn" && (
                  <>
                    {autoRomaji && !romajiTouched && <span className="shrink-0 text-[11px] text-ink-dim">自动生成 · 可修改</span>}
                    <button
                      type="button"
                      onClick={() => {
                        setTitles((old) => ({ ...old, "ja-Latn": "" }));
                        setRomajiTouched(true);
                      }}
                      title="清空，保存时按日文标题重新生成"
                      className="shrink-0 rounded-md p-2 text-ink-dim hover:bg-control hover:text-ink"
                    >
                      <RotateCcw className="size-3.5" aria-hidden="true" />
                    </button>
                  </>
                )}
              </div>
            </div>
          ))}
        </div>
        <div className="mt-3 flex items-center gap-3">
          <button
            type="button"
            onClick={() => void saveTitles()}
            className="h-9 rounded-lg bg-accent px-4 text-[13px] font-semibold text-white hover:brightness-110"
          >
            保存标题
          </button>
          {saved && <span className="text-xs text-online">{saved}</span>}
        </div>

        <h3 className="mt-7 mb-2 text-[13px] font-semibold text-ink-dim">标签（加 / 拿掉马上生效）</h3>
        <div className="flex flex-col gap-3">
          {KINDS_FOR[kind].map((k) => (
            <KindRow
              key={k}
              scope={kind}
              kind={k}
              linked={entities.filter((e) => e.kind === k)}
              onLink={(e) => void link(e)}
              onUnlink={(e) => void unlink(e)}
              onError={setError}
            />
          ))}
        </div>
        {error && <p className="mt-4 rounded-lg bg-selected px-3 py-2 text-[13px] text-accent-hover">{error}</p>}
      </div>
    </Modal>
  );
}

/** 一种标签（例如「作者」）：已经有的 + 输入框（有提示、可以新建） */
function KindRow(props: {
  /** 作品是漫画还是视频：只提示 / 新建那一边的标签 */
  scope: Kind;
  kind: EntityKind;
  linked: Entity[];
  onLink: (entity: Entity) => void;
  onUnlink: (entity: Entity) => void;
  onError: (text: string) => void;
}): React.JSX.Element {
  const { scope, kind, linked, onLink, onUnlink, onError } = props;
  const [order] = useNameOrder();
  const [text, setText] = useState("");
  const [suggestions, setSuggestions] = useState<Entity[]>([]);
  const [active, setActive] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);

  // 打字停 150 毫秒再问后端（不要每打一个字就查一次）
  useEffect(() => {
    if (!text.trim()) {
      setSuggestions([]);
      return;
    }
    const timer = window.setTimeout(() => {
      api.suggestEntities(scope, kind, text).then((list) => {
        setSuggestions(list.filter((e) => !linked.some((l) => l.id === e.id)));
        setActive(0);
      }, console.error);
    }, 150);
    return () => window.clearTimeout(timer);
  }, [text, scope, kind, linked]);

  // 选项：提示的那些 + 最后一个「新建」（名称完全一样的已经存在就不给新建）
  const exact = suggestions.some((e) => e.names.some((n) => n.value.trim().toLowerCase() === text.trim().toLowerCase()));
  const canCreate = text.trim() !== "" && !exact;
  const optionCount = suggestions.length + (canCreate ? 1 : 0);

  const choose = async (index: number): Promise<void> => {
    const picked = suggestions[index];
    try {
      if (picked) {
        onLink(picked);
      } else if (canCreate) {
        const value = text.trim();
        const created = await api.createEntity(scope, kind, [{ lang: guessLang(value, kind), value, isAlias: false, isAuto: false }]);
        onLink(created);
      }
      setText("");
      setSuggestions([]);
      inputRef.current?.focus();
    } catch (e) {
      onError(errorText(e));
    }
  };

  return (
    <div className="flex items-start gap-3">
      <span className="w-12 shrink-0 pt-2 text-[13px] text-ink-dim">{KIND_LABEL[kind]}</span>
      <div className="flex min-w-0 flex-1 flex-wrap items-center gap-1.5">
        {linked.map((e) => (
          <span key={e.id} className="flex items-center gap-1 rounded-md border border-border bg-control py-1 pr-1 pl-2 text-[13px]">
            {displayName(e, order)}
            <button
              type="button"
              onClick={() => onUnlink(e)}
              aria-label={`拿掉「${displayName(e, order)}」`}
              className="rounded p-0.5 text-ink-dim hover:bg-border hover:text-ink"
            >
              <X className="size-3" aria-hidden="true" />
            </button>
          </span>
        ))}
        <div className="relative min-w-[200px] flex-1">
          <input
            ref={inputRef}
            value={text}
            onChange={(e) => setText(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "ArrowDown") setActive((a) => Math.min(optionCount - 1, a + 1));
              else if (e.key === "ArrowUp") setActive((a) => Math.max(0, a - 1));
              else if (e.key === "Enter" && optionCount > 0) void choose(active);
              else if (e.key === "Escape" && text) setText("");
              else return;
              e.preventDefault();
              e.stopPropagation(); // Esc 只清空输入框，不关窗口
            }}
            placeholder={`加${KIND_LABEL[kind]}…（打中文、日文、罗马字都行）`}
            aria-label={`加${KIND_LABEL[kind]}`}
            className="h-8 w-full rounded-md border border-dashed border-border bg-transparent px-2 text-[13px] outline-none focus:border-accent focus:border-solid"
          />
          {optionCount > 0 && (
            <ul className="absolute top-full right-0 left-0 z-10 mt-1 max-h-64 overflow-y-auto rounded-lg border border-border bg-panel py-1 shadow-xl">
              {suggestions.map((e, i) => (
                <li key={e.id}>
                  <button
                    type="button"
                    onMouseDown={(ev) => ev.preventDefault()}
                    onClick={() => void choose(i)}
                    className={`flex w-full items-center gap-2 px-3 py-1.5 text-left text-[13px] ${i === active ? "bg-control" : ""}`}
                  >
                    <span className="truncate">{displayName(e, order)}</span>
                    {secondaryName(e, order) && <span className="truncate text-xs text-ink-dim">{secondaryName(e, order)}</span>}
                    <span className="ml-auto shrink-0 text-xs text-ink-dim">{e.itemCount} 部</span>
                  </button>
                </li>
              ))}
              {canCreate && (
                <li>
                  <button
                    type="button"
                    onMouseDown={(ev) => ev.preventDefault()}
                    onClick={() => void choose(suggestions.length)}
                    className={`flex w-full items-center gap-2 px-3 py-1.5 text-left text-[13px] text-accent-hover ${
                      active === suggestions.length ? "bg-control" : ""
                    }`}
                  >
                    <Plus className="size-3.5" aria-hidden="true" />
                    新建{KIND_LABEL[kind]}「{text.trim()}」
                  </button>
                </li>
              )}
            </ul>
          )}
        </div>
      </div>
    </div>
  );
}
