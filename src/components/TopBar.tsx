import { Plus, Search } from "lucide-react";
import type { Kind, LibraryDir } from "../api";

/**
 * 顶栏（设计稿 Main.dc.html 的 header）。
 * 「标签 / 收藏夹 / 统计」和搜索框先放着、点不了，对应的里程碑做到时再接上。
 */
export default function TopBar(props: {
  kind: Kind;
  onKind: (kind: Kind) => void;
  dirs: LibraryDir[];
  onOpenLibrary: () => void;
  /** 设置页开着时为 true（「设置」显示成选中） */
  settingsOpen: boolean;
  onSettings: () => void;
}): React.JSX.Element {
  const { kind, onKind, dirs, onOpenLibrary, settingsOpen, onSettings } = props;
  // 同一块硬盘上可能有好几个目录：按硬盘合并
  const volumes = [...new Map(dirs.map((d) => [d.volumeId, d])).values()];
  const offline = volumes.filter((v) => !v.online);

  const tab = (value: Kind, label: string): React.JSX.Element => (
    <button
      type="button"
      onClick={() => onKind(value)}
      aria-current={kind === value && !settingsOpen ? "page" : undefined}
      className={`border-b-2 px-3.5 py-2.5 ${
        kind === value && !settingsOpen ? "border-accent font-semibold text-ink" : "border-transparent text-ink-dim hover:text-ink"
      }`}
    >
      {label}
    </button>
  );
  const later = (label: string, milestone: string): React.JSX.Element => (
    <span title={`${milestone} 再做`} className="cursor-not-allowed px-3.5 py-2.5 text-ink-dim/50">
      {label}
    </span>
  );

  return (
    <header className="sticky top-0 z-30 flex flex-wrap items-center gap-6 border-b border-black bg-topbar px-10 py-3">
      <div className="text-lg font-bold">漫画视频库</div>
      <nav className="flex gap-1">
        {tab("manga", "漫画")}
        {tab("video", "视频")}
        {later("标签", "M4")}
        {later("收藏夹", "M5")}
      </nav>
      <label className="flex h-10 min-w-0 flex-[1_1_260px] items-center gap-2 rounded-lg border border-border bg-control px-3 text-ink-dim">
        <Search className="size-4" aria-hidden="true" />
        <input
          type="search"
          disabled
          aria-label="搜索"
          placeholder="搜索（M4 再做）"
          className="min-w-0 flex-1 bg-transparent text-ink outline-none placeholder:text-ink-dim/60"
        />
      </label>
      <nav className="flex gap-1">
        {later("统计", "M7")}
        <button
          type="button"
          onClick={onSettings}
          aria-current={settingsOpen ? "page" : undefined}
          className={`border-b-2 px-3.5 py-2.5 ${
            settingsOpen ? "border-accent font-semibold text-ink" : "border-transparent text-ink-dim hover:text-ink"
          }`}
        >
          设置
        </button>
      </nav>
      {/* 硬盘状态只是显示（鼠标停留看每个目录），不能点 */}
      {dirs.length > 0 && (
        <div
          role="status"
          title={dirs.map((d) => `${d.online ? "在线" : "离线"}  ${d.volumeLabel}  ${d.path}`).join("\n")}
          className={`flex cursor-default items-center gap-2 rounded-full px-3 py-1.5 text-xs ${
            offline.length > 0 ? "bg-[#2a2314] text-marker" : "bg-[#16261b] text-online"
          }`}
        >
          <span className={`size-2 rounded-full ${offline.length > 0 ? "bg-marker" : "bg-online"}`} />
          {offline.length === 1
            ? `${offline[0]?.volumeLabel} 离线 · 仍可浏览`
            : offline.length > 1
              ? `${offline.length} 块硬盘离线 · 仍可浏览`
              : volumes.length === 1
                ? `${volumes[0]?.volumeLabel} 在线`
                : `${volumes.length} 块硬盘在线`}
        </div>
      )}
      <button
        type="button"
        onClick={onOpenLibrary}
        className="flex h-10 items-center gap-1.5 rounded-lg bg-accent px-4 font-semibold text-white hover:brightness-110"
      >
        <Plus className="size-4" aria-hidden="true" />
        添加目录
      </button>
    </header>
  );
}
