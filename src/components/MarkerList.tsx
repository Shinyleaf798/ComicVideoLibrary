import { useEffect, useRef, useState } from "react";
import { Bookmark, ChevronDown, Pencil, Trash2 } from "lucide-react";
import { media, type Marker } from "../api";
import { formatDuration, parseTime } from "../format";

/**
 * 时间标记列表（设计稿 VideoDetail.dc.html 的「时间标记」区块）。
 *
 * - 可以展开 / 收起（记在设置里）
 * - 每一条：截图、时间、名称；点了跳过去，铅笔编辑、垃圾桶删除
 * - 编辑：名称、开始时间、结束时间（填了就是片段，进度条上整段高亮），可以「设为当前时间」
 */
export default function MarkerList(props: {
  markers: Marker[];
  open: boolean;
  onToggle: () => void;
  /** 现在播到第几秒（「＋ 在 1:23 添加标记」用） */
  now: number;
  /** 刚加好、要马上编辑名称的那一条 */
  editingId: number | null;
  setEditingId: (id: number | null) => void;
  /** 每次标记重新截图后变一下，让截图重新载入 */
  thumbVersion: number;
  onAdd: () => void;
  onJump: (marker: Marker) => void;
  onSave: (marker: Marker, startS: number, endS: number | null, label: string) => Promise<void>;
  onDelete: (marker: Marker) => void;
  /** 跳转时用 mpv（内置播放器放不了的格式） */
  external: boolean;
}): React.JSX.Element {
  const { markers, open, onToggle, now, editingId, setEditingId, thumbVersion, onAdd, onJump, onSave, onDelete, external } = props;

  return (
    <section className="flex flex-col gap-2.5 rounded-[10px] border border-control bg-panel p-4">
      <div className="flex items-center gap-3">
        <button type="button" onClick={onToggle} aria-expanded={open} className="flex flex-1 items-center gap-2 text-left">
          <ChevronDown className={`size-4 transition-transform ${open ? "" : "-rotate-90"}`} aria-hidden="true" />
          <span className="font-semibold">时间标记</span>
          <span className="text-xs text-ink-dim">
            {markers.length} 个 · {external ? "点了用 mpv 从那里开始放" : "点了跳过去"}
          </span>
        </button>
        <button
          type="button"
          onClick={onAdd}
          className="flex h-9 items-center gap-1.5 rounded-lg border border-[#5c4a1f] bg-[#2a2314] px-3 text-[13px] text-marker hover:brightness-125"
        >
          <Bookmark className="size-3.5" aria-hidden="true" />＋ 在 {formatDuration(now)} 添加标记
        </button>
      </div>

      {open &&
        (markers.length === 0 ? (
          <p className="px-1 py-2 text-[13px] text-ink-dim">还没有标记。播放时按 M，或点上面的按钮，在当前时间加一个。</p>
        ) : (
          <ul className="flex flex-col gap-1.5">
            {markers.map((m) =>
              editingId === m.id ? (
                <MarkerEditor
                  key={m.id}
                  marker={m}
                  now={now}
                  onCancel={() => setEditingId(null)}
                  onSave={async (start, end, label) => {
                    await onSave(m, start, end, label);
                    setEditingId(null);
                  }}
                />
              ) : (
                <li key={m.id} className="group flex items-center gap-3 rounded-lg p-1.5 hover:bg-control">
                  <button type="button" onClick={() => onJump(m)} className="flex min-w-0 flex-1 items-center gap-3 text-left">
                    <span className="relative h-[54px] w-24 shrink-0 overflow-hidden rounded bg-black">
                      {m.hasThumb && (
                        <img src={media.marker(m.id, thumbVersion)} alt="" loading="lazy" className="size-full object-cover" />
                      )}
                      <span className="absolute right-1 bottom-1 rounded bg-black/75 px-1 font-mono text-[11px] text-marker">
                        {formatDuration(m.startS)}
                      </span>
                    </span>
                    <span className="flex min-w-0 flex-col gap-0.5">
                      <span className={`truncate ${m.label ? "" : "text-ink-dim italic"}`}>{m.label || "（未命名）"}</span>
                      <span className="font-mono text-xs text-ink-dim">
                        {m.endS != null
                          ? `片段 ${formatDuration(m.startS)} – ${formatDuration(m.endS)}（${formatDuration(m.endS - m.startS)}）`
                          : `单点 ${formatDuration(m.startS)}`}
                      </span>
                    </span>
                  </button>
                  <button
                    type="button"
                    onClick={() => setEditingId(m.id)}
                    aria-label="编辑标记"
                    className="rounded-md p-2 text-ink-dim opacity-0 group-hover:opacity-100 hover:bg-border hover:text-ink focus:opacity-100"
                  >
                    <Pencil className="size-4" aria-hidden="true" />
                  </button>
                  <button
                    type="button"
                    onClick={() => onDelete(m)}
                    aria-label="删除标记"
                    className="rounded-md p-2 text-ink-dim opacity-0 group-hover:opacity-100 hover:bg-border hover:text-accent-hover focus:opacity-100"
                  >
                    <Trash2 className="size-4" aria-hidden="true" />
                  </button>
                </li>
              ),
            )}
          </ul>
        ))}
    </section>
  );
}

/** 编辑一条标记：名称、开始、结束（空的 = 单点） */
function MarkerEditor(props: {
  marker: Marker;
  now: number;
  onCancel: () => void;
  onSave: (startS: number, endS: number | null, label: string) => Promise<void>;
}): React.JSX.Element {
  const { marker, now, onCancel, onSave } = props;
  const [label, setLabel] = useState(marker.label);
  const [start, setStart] = useState(formatDuration(marker.startS));
  const [end, setEnd] = useState(marker.endS != null ? formatDuration(marker.endS) : "");
  const [error, setError] = useState<string | null>(null);
  const labelRef = useRef<HTMLInputElement>(null);

  useEffect(() => labelRef.current?.focus(), []);

  const save = async (): Promise<void> => {
    const startS = parseTime(start);
    const endS = end.trim() ? parseTime(end) : null;
    if (startS == null) return setError("开始时间看不懂，例如 1:23 或 1:02:03");
    if (end.trim() && endS == null) return setError("结束时间看不懂");
    if (endS != null && endS <= startS) return setError("结束时间要比开始时间晚");
    try {
      await onSave(startS, endS, label);
    } catch (e) {
      setError(String(e));
    }
  };

  const input = "h-8 rounded-md border border-border bg-control px-2 text-[13px] outline-none focus:border-accent";
  const nowButton = (set: (v: string) => void): React.JSX.Element => (
    <button type="button" onClick={() => set(formatDuration(now))} className="text-xs text-ink-dim underline hover:text-ink">
      设为当前时间
    </button>
  );
  return (
    <li
      className="flex flex-col gap-2 rounded-lg border border-border bg-bg p-3"
      onKeyDown={(e) => {
        if (e.key === "Enter") void save();
        if (e.key === "Escape") onCancel();
      }}
    >
      <input
        ref={labelRef}
        value={label}
        onChange={(e) => setLabel(e.target.value)}
        placeholder="名称（可以不填）"
        aria-label="标记名称"
        className={input}
      />
      <div className="flex flex-wrap items-center gap-x-4 gap-y-2 text-[13px]">
        <label className="flex items-center gap-2">
          开始
          <input value={start} onChange={(e) => setStart(e.target.value)} className={`${input} w-24 font-mono`} />
        </label>
        {nowButton(setStart)}
        <label className="flex items-center gap-2">
          结束
          <input
            value={end}
            onChange={(e) => setEnd(e.target.value)}
            placeholder="空 = 单点"
            className={`${input} w-24 font-mono`}
          />
        </label>
        {nowButton(setEnd)}
      </div>
      {error && <p className="text-xs text-accent-hover">{error}</p>}
      <div className="flex justify-end gap-2">
        <button type="button" onClick={onCancel} className="h-8 rounded-md border border-border px-3 text-[13px] hover:bg-control">
          取消
        </button>
        <button type="button" onClick={() => void save()} className="h-8 rounded-md bg-accent px-4 text-[13px] font-semibold text-white">
          保存（Enter）
        </button>
      </div>
    </li>
  );
}
