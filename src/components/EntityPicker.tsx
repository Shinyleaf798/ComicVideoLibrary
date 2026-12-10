import { useEffect, useRef, useState } from "react";
import { api, type Entity, type EntityKind, type Kind } from "../api";
import { KIND_LABEL, displayName, secondaryName, useNameOrder } from "../names";
import Segmented from "./Segmented";

/**
 * 挑一个标签：先选种类，再打字找（中文、日文、罗马字都行）。
 * 筛选页的「添加条件」、批量编辑的「加标签」共用。只挑已经有的（新建在详情页或标签管理页）。
 */
export default function EntityPicker(props: {
  scope: Kind;
  kinds: EntityKind[];
  /** 已经挑过的（不再出现在提示里） */
  exclude?: number[];
  onPick: (entity: Entity) => void;
  placeholder?: string;
}): React.JSX.Element {
  const { scope, kinds, exclude = [], onPick, placeholder } = props;
  const [kind, setKind] = useState<EntityKind>(kinds[0] ?? "tag");
  const [text, setText] = useState("");
  const [list, setList] = useState<Entity[]>([]);
  const [active, setActive] = useState(0);
  const [order] = useNameOrder();
  const inputRef = useRef<HTMLInputElement>(null);
  const excludeKey = exclude.join(",");

  // 没打字时列出这一类最常用的；打字时找对得上的
  useEffect(() => {
    let stale = false;
    const timer = window.setTimeout(
      () => {
        const request = text.trim() ? api.suggestEntities(scope, kind, text, 20) : api.listEntities(scope, kind);
        request.then((found) => {
          if (stale) return;
          const skip = new Set(excludeKey ? excludeKey.split(",").map(Number) : []);
          setList(found.filter((e) => !skip.has(e.id)).slice(0, 20));
          setActive(0);
        }, console.error);
      },
      text ? 150 : 0,
    );
    return () => {
      stale = true;
      window.clearTimeout(timer);
    };
  }, [scope, kind, text, excludeKey]);

  const pick = (e: Entity | undefined): void => {
    if (!e) return;
    onPick(e);
    setText("");
    inputRef.current?.focus();
  };

  return (
    <div className="flex flex-col gap-2">
      {kinds.length > 1 && (
        <Segmented size="sm" label="种类" options={kinds.map((k) => [k, KIND_LABEL[k]] as const)} value={kind} onChange={setKind} />
      )}
      <input
        ref={inputRef}
        autoFocus
        value={text}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "ArrowDown") setActive((a) => Math.min(list.length - 1, a + 1));
          else if (e.key === "ArrowUp") setActive((a) => Math.max(0, a - 1));
          else if (e.key === "Enter") pick(list[active]);
          else return;
          e.preventDefault();
        }}
        placeholder={placeholder ?? `找${KIND_LABEL[kind]}…`}
        aria-label={`找${KIND_LABEL[kind]}`}
        className="h-9 rounded-md border border-border bg-control px-2.5 text-[13px] outline-none focus:border-accent"
      />
      <ul className="max-h-64 overflow-y-auto rounded-lg border border-control">
        {list.length === 0 && <li className="px-3 py-2 text-[13px] text-ink-dim">没有对得上的{KIND_LABEL[kind]}</li>}
        {list.map((e, i) => (
          <li key={e.id}>
            <button
              type="button"
              onClick={() => pick(e)}
              onMouseEnter={() => setActive(i)}
              className={`flex w-full items-center gap-2 px-3 py-1.5 text-left text-[13px] ${i === active ? "bg-control" : ""}`}
            >
              <span className="truncate">{displayName(e, order)}</span>
              {secondaryName(e, order) && <span className="truncate text-xs text-ink-dim">{secondaryName(e, order)}</span>}
              <span className="ml-auto shrink-0 text-xs text-ink-dim">{e.itemCount} 部</span>
            </button>
          </li>
        ))}
      </ul>
    </div>
  );
}
