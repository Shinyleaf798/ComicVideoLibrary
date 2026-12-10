import { useEffect, useState } from "react";
import { Check, Plus } from "lucide-react";
import { api, errorText, type CollectionInfo, type Kind } from "../api";
import Modal from "./Modal";

/**
 * 「加入收藏夹」窗口（设计稿 AddToCollection.dc.html）：勾选就加进去、取消勾选就拿出来，马上生效。
 * 只列普通收藏夹（智能收藏夹是按条件自动的，不能手动放）。可以在这里直接新建一个。
 */
export default function AddToCollection(props: { itemId: number; kind: Kind; onClose: () => void }): React.JSX.Element {
  const { itemId, kind, onClose } = props;
  const [list, setList] = useState<CollectionInfo[]>([]);
  const [member, setMember] = useState<Set<number>>(new Set());
  const [newName, setNewName] = useState("");
  const [error, setError] = useState<string | null>(null);

  const load = (): void => {
    api.listCollections(kind).then((all) => setList(all.filter((c) => !c.smart)), (e: unknown) => setError(errorText(e)));
    api.itemCollections(itemId).then((ids) => setMember(new Set(ids)), console.error);
  };
  useEffect(load, [itemId, kind]); // eslint-disable-line react-hooks/exhaustive-deps

  const toggle = async (c: CollectionInfo): Promise<void> => {
    const on = !member.has(c.id);
    try {
      await api.setItemCollection(itemId, c.id, on);
      setMember((old) => {
        const next = new Set(old);
        if (on) next.add(c.id);
        else next.delete(c.id);
        return next;
      });
    } catch (e) {
      setError(errorText(e));
    }
  };

  const create = async (): Promise<void> => {
    if (!newName.trim()) return;
    try {
      const id = await api.createCollection(kind, newName.trim());
      await api.setItemCollection(itemId, id, true);
      setNewName("");
      load();
    } catch (e) {
      setError(errorText(e));
    }
  };

  return (
    <Modal label="加入收藏夹" onClose={onClose} maxWidth="max-w-sm">
      <div className="flex flex-col gap-3 overflow-y-auto p-5">
        <h2 className="text-base font-bold">加入{kind === "manga" ? "漫画" : "视频"}收藏夹</h2>
        <p className="-mt-2 text-xs text-ink-dim">勾选就加进去，取消就拿出来，马上生效</p>
        <ul className="flex flex-col gap-1">
          {list.length === 0 && <li className="text-[13px] text-ink-dim">还没有收藏夹，在下面新建一个。</li>}
          {list.map((c) => {
            const on = member.has(c.id);
            return (
              <li key={c.id}>
                <button
                  type="button"
                  onClick={() => void toggle(c)}
                  aria-pressed={on}
                  className={`flex w-full items-center gap-3 rounded-lg border px-3 py-2 text-left text-[13px] ${
                    on ? "border-[#5c2a36] bg-[#3d1f27]" : "border-control hover:bg-control"
                  }`}
                >
                  <span
                    className={`flex size-4 items-center justify-center rounded border ${on ? "border-accent bg-accent" : "border-border"}`}
                  >
                    {on && <Check className="size-3 text-white" aria-hidden="true" />}
                  </span>
                  <span className="flex-1 truncate">{c.name}</span>
                  <span className="text-xs text-ink-dim">{c.itemCount}</span>
                </button>
              </li>
            );
          })}
        </ul>
        <div className="flex gap-2">
          <input
            value={newName}
            onChange={(e) => setNewName(e.target.value)}
            onKeyDown={(e) => e.key === "Enter" && void create()}
            placeholder="新收藏夹的名字"
            className="h-9 min-w-0 flex-1 rounded-md border border-border bg-control px-2.5 text-[13px] outline-none focus:border-accent"
          />
          <button
            type="button"
            onClick={() => void create()}
            disabled={!newName.trim()}
            className="flex h-9 items-center gap-1 rounded-md bg-accent px-3 text-[13px] font-semibold text-white disabled:opacity-40"
          >
            <Plus className="size-3.5" aria-hidden="true" />
            新建并加入
          </button>
        </div>
        {error && <p className="text-[13px] text-accent-hover">{error}</p>}
        <div className="flex justify-end">
          <button type="button" onClick={onClose} className="h-9 rounded-lg border border-border px-4 text-[13px] hover:bg-control">
            完成
          </button>
        </div>
      </div>
    </Modal>
  );
}
