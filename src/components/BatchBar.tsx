import { useEffect, useRef, useState } from "react";
import { Check, FolderPlus, Tag, TagsIcon, Trash2, X } from "lucide-react";
import { api, errorText, type BatchOp, type CollectionInfo, type Entity, type Kind } from "../api";
import { KINDS_FOR, KIND_LABEL, displayName, useNameOrder } from "../names";
import EntityPicker from "./EntityPicker";
import Modal from "./Modal";

type Dialog = "add" | "remove" | "collections" | "hide" | null;

/**
 * 多选后的批量操作栏（设计稿 BatchEdit.dc.html），固定在画面最下面。
 * 设计稿里的「设置语言」拿掉了（用户只收中文作品）。
 * 每一项做完都可以按 Ctrl+Z 撤销（后端 batch.rs 记着上一次改了什么）。
 */
export default function BatchBar(props: {
  kind: Kind;
  selected: number[];
  onSelectPage: () => void;
  onClear: () => void;
  onExit: () => void;
  /** 做完一件事：显示说明、重新载入网格 */
  onDone: (message: string) => void;
}): React.JSX.Element {
  const { kind, selected, onSelectPage, onClear, onExit, onDone } = props;
  // 告诉抓取进度条（固定在底部）：工具列有多高，进度条就排在它上面一排
  const barRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const el = barRef.current;
    if (!el) return;
    const root = document.documentElement;
    const ro = new ResizeObserver(() => root.style.setProperty("--batchbar-h", `${el.offsetHeight}px`));
    ro.observe(el);
    return () => {
      ro.disconnect();
      root.style.removeProperty("--batchbar-h");
    };
  }, []);
  const [dialog, setDialog] = useState<Dialog>(null);
  const [error, setError] = useState<string | null>(null);
  const unit = kind === "manga" ? "本" : "部";
  const n = selected.length;

  const apply = async (op: BatchOp): Promise<void> => {
    setError(null);
    try {
      const r = await api.batchApply(selected, op);
      setDialog(null);
      onDone(`${r.label}（按 Ctrl+Z 可以撤销）`);
    } catch (e) {
      setError(errorText(e));
    }
  };

  const action = (d: Dialog, icon: React.ReactNode, label: string): React.JSX.Element => (
    <button
      type="button"
      disabled={n === 0}
      onClick={() => setDialog(d)}
      className="flex h-9 items-center gap-1.5 rounded-lg border border-border px-3 text-[13px] enabled:hover:bg-control disabled:opacity-40"
    >
      {icon}
      {label}
    </button>
  );

  return (
    <>
      {/* 占位：工具列固定在视窗底部，这里留同样的高度，最后一排不会被挡住 */}
      <div className="mt-6" style={{ height: "var(--batchbar-h, 60px)" }} aria-hidden="true" />
      {/* 固定在视窗底部、左右填满（和抓取进度条一样），捲到底也不会被推上去 */}
      <div ref={barRef} className="fixed inset-x-0 bottom-0 z-20 border-t border-black bg-topbar/95 px-10 py-3 backdrop-blur">
        <div className="mx-auto flex max-w-[1200px] flex-wrap items-center gap-2">
          <span className="mr-2 font-semibold">
            已选 {n} {unit}
          </span>
          <button type="button" onClick={onSelectPage} className="text-[13px] text-ink-dim underline hover:text-ink">
            全选本页
          </button>
          <button type="button" onClick={onClear} disabled={n === 0} className="text-[13px] text-ink-dim underline enabled:hover:text-ink disabled:opacity-40">
            清除选择
          </button>
          <span className="mx-1 h-5 w-px bg-border" />
          {action("add", <Tag className="size-3.5" aria-hidden="true" />, "加标签…")}
          {action("remove", <TagsIcon className="size-3.5" aria-hidden="true" />, "移除标签…")}
          {action("collections", <FolderPlus className="size-3.5" aria-hidden="true" />, "加入收藏夹…")}
          {kind === "manga" && (
            <button
              type="button"
              disabled={n === 0}
              onClick={() =>
                api.fetchBatch(selected).then(
                  () => onDone(`开始按编号抓 ${n} ${unit}的资料（底部有进度，只补空的、不覆盖）`),
                  (e: unknown) => setError(errorText(e)),
                )
              }
              title="在背景一部一部抓（每部至少间隔 3 秒），只补空的、不覆盖现有的，跳过清单里的 tag 不要"
              className="h-9 rounded-lg border border-border px-3 text-[13px] enabled:hover:bg-control disabled:opacity-40"
            >
              按编号抓取资料
            </button>
          )}
          {action("hide", <Trash2 className="size-3.5" aria-hidden="true" />, "从库里移除")}
          <span className="flex-1" />
          <span className="text-xs text-ink-dim">做错了按 Ctrl+Z 撤销上一次</span>
          <button
            type="button"
            onClick={onExit}
            className="flex h-9 items-center gap-1.5 rounded-lg bg-accent px-3 text-[13px] font-semibold text-white hover:brightness-110"
          >
            <Check className="size-3.5" aria-hidden="true" />
            退出多选
          </button>
        </div>
        {error && <p className="mx-auto mt-2 max-w-[1200px] text-[13px] text-accent-hover">{error}</p>}
      </div>

      {dialog === "add" && <AddTagsDialog kind={kind} count={n} unit={unit} onClose={() => setDialog(null)} onApply={apply} />}
      {dialog === "remove" && <RemoveTagsDialog selected={selected} unit={unit} onClose={() => setDialog(null)} onApply={apply} />}
      {dialog === "collections" && <CollectionsDialog kind={kind} count={n} unit={unit} onClose={() => setDialog(null)} onApply={apply} />}
      {dialog === "hide" && (
        <Modal label="从库里移除" onClose={() => setDialog(null)} maxWidth="max-w-sm">
          <div className="p-5">
            <h2 className="mb-2 text-base font-bold">
              从库里移除 {n} {unit}？
            </h2>
            <p className="text-[13px] text-ink-dim">
              只是在软件里看不到，<strong className="text-ink">硬盘上的文件不会删</strong>，重新扫描也不会再加回来。
              做错了马上按 Ctrl+Z 可以拿回来。
            </p>
            <div className="mt-4 flex justify-end gap-2">
              <button type="button" onClick={() => setDialog(null)} className="h-9 rounded-lg border border-border px-4 text-[13px] hover:bg-control">
                取消
              </button>
              <button
                type="button"
                onClick={() => void apply({ op: "hide" })}
                className="h-9 rounded-lg bg-accent px-4 text-[13px] font-semibold text-white"
              >
                移除
              </button>
            </div>
          </div>
        </Modal>
      )}
    </>
  );
}

/** 加标签：先挑好几个（可以跨种类），再一次加上去 */
function AddTagsDialog(props: {
  kind: Kind;
  count: number;
  unit: string;
  onClose: () => void;
  onApply: (op: BatchOp) => Promise<void>;
}): React.JSX.Element {
  const { kind, count, unit, onClose, onApply } = props;
  const [picked, setPicked] = useState<Entity[]>([]);
  const [order] = useNameOrder();
  return (
    <Modal label="加标签" onClose={onClose} maxWidth="max-w-md">
      <div className="flex flex-col gap-3 p-5">
        <h2 className="text-base font-bold">加标签</h2>
        <div className="flex min-h-8 flex-wrap gap-1.5">
          {picked.length === 0 && <span className="text-[13px] text-ink-dim">在下面挑，可以挑好几个</span>}
          {picked.map((e) => (
            <span key={e.id} className="flex items-center gap-1 rounded-md border border-[#5c2a36] bg-[#3d1f27] py-0.5 pr-1 pl-2 text-[13px] text-accent-hover">
              <span className="text-[11px] opacity-80">{KIND_LABEL[e.kind]}:</span>
              {displayName(e, order)}
              <button
                type="button"
                onClick={() => setPicked((list) => list.filter((x) => x.id !== e.id))}
                aria-label="拿掉"
                className="rounded p-0.5 hover:bg-black/20"
              >
                <X className="size-3" aria-hidden="true" />
              </button>
            </span>
          ))}
        </div>
        <EntityPicker
          scope={kind}
          kinds={KINDS_FOR[kind]}
          exclude={picked.map((e) => e.id)}
          onPick={(e) => setPicked((list) => [...list, e])}
        />
        <div className="flex justify-end gap-2">
          <button type="button" onClick={onClose} className="h-9 rounded-lg border border-border px-4 text-[13px] hover:bg-control">
            取消
          </button>
          <button
            type="button"
            disabled={picked.length === 0}
            onClick={() => void onApply({ op: "addEntities", entityIds: picked.map((e) => e.id) })}
            className="h-9 rounded-lg bg-accent px-4 text-[13px] font-semibold text-white disabled:opacity-40"
          >
            给 {count} {unit}加上这 {picked.length} 个标签
          </button>
        </div>
      </div>
    </Modal>
  );
}

/** 移除标签：列出选中的作品身上有的标签（带「几部有」），勾要拿掉的 */
function RemoveTagsDialog(props: {
  selected: number[];
  unit: string;
  onClose: () => void;
  onApply: (op: BatchOp) => Promise<void>;
}): React.JSX.Element {
  const { selected, unit, onClose, onApply } = props;
  const [tags, setTags] = useState<{ entity: Entity; count: number }[] | null>(null);
  const [picked, setPicked] = useState<number[]>([]);
  const [order] = useNameOrder();

  useEffect(() => {
    Promise.all(selected.map((id) => api.itemEntities(id))).then((lists) => {
      const map = new Map<number, { entity: Entity; count: number }>();
      for (const e of lists.flat()) {
        const old = map.get(e.id);
        map.set(e.id, { entity: e, count: (old?.count ?? 0) + 1 });
      }
      setTags([...map.values()].sort((a, b) => b.count - a.count));
    }, console.error);
  }, [selected]);

  return (
    <Modal label="移除标签" onClose={onClose} maxWidth="max-w-md">
      <div className="flex flex-col gap-3 p-5">
        <h2 className="text-base font-bold">移除标签</h2>
        {!tags ? (
          <p className="text-[13px] text-ink-dim">载入中…</p>
        ) : tags.length === 0 ? (
          <p className="text-[13px] text-ink-dim">选中的作品都没有标签。</p>
        ) : (
          <ul className="flex max-h-80 flex-col gap-1 overflow-y-auto">
            {tags.map(({ entity, count }) => {
              const on = picked.includes(entity.id);
              return (
                <li key={entity.id}>
                  <label className="flex cursor-pointer items-center gap-3 rounded-lg px-2 py-1.5 text-[13px] hover:bg-control">
                    <input
                      type="checkbox"
                      checked={on}
                      onChange={() => setPicked((list) => (on ? list.filter((x) => x !== entity.id) : [...list, entity.id]))}
                      className="accent-accent"
                    />
                    <span className="text-[11px] text-ink-dim">{KIND_LABEL[entity.kind]}</span>
                    <span className="flex-1 truncate">{displayName(entity, order)}</span>
                    <span className="text-xs text-ink-dim">
                      {count} / {selected.length} {unit}有
                    </span>
                  </label>
                </li>
              );
            })}
          </ul>
        )}
        <div className="flex justify-end gap-2">
          <button type="button" onClick={onClose} className="h-9 rounded-lg border border-border px-4 text-[13px] hover:bg-control">
            取消
          </button>
          <button
            type="button"
            disabled={picked.length === 0}
            onClick={() => void onApply({ op: "removeEntities", entityIds: picked })}
            className="h-9 rounded-lg bg-accent px-4 text-[13px] font-semibold text-white disabled:opacity-40"
          >
            移除这 {picked.length} 个标签
          </button>
        </div>
      </div>
    </Modal>
  );
}

/** 加入收藏夹：勾几个收藏夹，一次加进去 */
function CollectionsDialog(props: {
  kind: Kind;
  count: number;
  unit: string;
  onClose: () => void;
  onApply: (op: BatchOp) => Promise<void>;
}): React.JSX.Element {
  const { kind, count, unit, onClose, onApply } = props;
  const [list, setList] = useState<CollectionInfo[]>([]);
  const [picked, setPicked] = useState<number[]>([]);
  const [newName, setNewName] = useState("");

  const load = (): void => {
    api.listCollections(kind).then((all) => setList(all.filter((c) => !c.smart)), console.error);
  };
  useEffect(load, [kind]); // eslint-disable-line react-hooks/exhaustive-deps

  return (
    <Modal label="加入收藏夹" onClose={onClose} maxWidth="max-w-sm">
      <div className="flex flex-col gap-3 p-5">
        <h2 className="text-base font-bold">加入收藏夹</h2>
        <ul className="flex max-h-72 flex-col gap-1 overflow-y-auto">
          {list.length === 0 && <li className="text-[13px] text-ink-dim">还没有收藏夹，在下面新建一个。</li>}
          {list.map((c) => {
            const on = picked.includes(c.id);
            return (
              <li key={c.id}>
                <label className="flex cursor-pointer items-center gap-3 rounded-lg px-2 py-1.5 text-[13px] hover:bg-control">
                  <input
                    type="checkbox"
                    checked={on}
                    onChange={() => setPicked((l) => (on ? l.filter((x) => x !== c.id) : [...l, c.id]))}
                    className="accent-accent"
                  />
                  <span className="flex-1 truncate">{c.name}</span>
                  <span className="text-xs text-ink-dim">{c.itemCount}</span>
                </label>
              </li>
            );
          })}
        </ul>
        <div className="flex gap-2">
          <input
            value={newName}
            onChange={(e) => setNewName(e.target.value)}
            placeholder="新收藏夹的名字"
            className="h-9 min-w-0 flex-1 rounded-md border border-border bg-control px-2.5 text-[13px] outline-none focus:border-accent"
          />
          <button
            type="button"
            disabled={!newName.trim()}
            onClick={() =>
              api.createCollection(kind, newName.trim()).then((id) => {
                setNewName("");
                setPicked((l) => [...l, id]);
                load();
              }, console.error)
            }
            className="h-9 rounded-md border border-border px-3 text-[13px] enabled:hover:bg-control disabled:opacity-40"
          >
            新建
          </button>
        </div>
        <div className="flex justify-end gap-2">
          <button type="button" onClick={onClose} className="h-9 rounded-lg border border-border px-4 text-[13px] hover:bg-control">
            取消
          </button>
          <button
            type="button"
            disabled={picked.length === 0}
            onClick={() => void onApply({ op: "addToCollections", collectionIds: picked })}
            className="h-9 rounded-lg bg-accent px-4 text-[13px] font-semibold text-white disabled:opacity-40"
          >
            把 {count} {unit}加进 {picked.length} 个收藏夹
          </button>
        </div>
      </div>
    </Modal>
  );
}
