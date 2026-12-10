import { useEffect, useState } from "react";
import { Plus, Search } from "lucide-react";
import type { Kind, LibraryDir } from "../api";

/**
 * 顶栏（设计稿 Main.dc.html 的 header）。
 * 「统计」先放着、点不了，M7 再接上。
 */
export default function TopBar(props: {
  kind: Kind;
  onKind: (kind: Kind) => void;
  dirs: LibraryDir[];
  onOpenLibrary: () => void;
  /** 设置页开着时为 true（「设置」显示成选中） */
  settingsOpen: boolean;
  onSettings: () => void;
  tagsOpen: boolean;
  onTags: () => void;
  collectionsOpen: boolean;
  onCollections: () => void;
  /** 现在的搜索词（在搜索页时显示在框里） */
  query: string;
  onSearch: (query: string) => void;
}): React.JSX.Element {
  const { kind, onKind, dirs, onOpenLibrary, settingsOpen, onSettings, tagsOpen, onTags, collectionsOpen, onCollections, query, onSearch } =
    props;
  const [text, setText] = useState(query);
  // 换了搜索词（例如点了搜索结果里的标签）框里跟着变
  useEffect(() => setText(query), [query]);
  const otherPage = settingsOpen || tagsOpen || collectionsOpen;
  // 同一块硬盘上可能有好几个目录：按硬盘合并
  const volumes = [...new Map(dirs.map((d) => [d.volumeId, d])).values()];
  const offline = volumes.filter((v) => !v.online);

  const tab = (value: Kind, label: string): React.JSX.Element => (
    <button
      type="button"
      onClick={() => onKind(value)}
      aria-current={kind === value && !otherPage ? "page" : undefined}
      className={`border-b-2 px-3.5 py-2.5 ${
        kind === value && !otherPage ? "border-accent font-semibold text-ink" : "border-transparent text-ink-dim hover:text-ink"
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
        <button
          type="button"
          onClick={onTags}
          aria-current={tagsOpen ? "page" : undefined}
          className={`border-b-2 px-3.5 py-2.5 ${
            tagsOpen ? "border-accent font-semibold text-ink" : "border-transparent text-ink-dim hover:text-ink"
          }`}
        >
          标签
        </button>
        <button
          type="button"
          onClick={onCollections}
          aria-current={collectionsOpen ? "page" : undefined}
          className={`border-b-2 px-3.5 py-2.5 ${
            collectionsOpen ? "border-accent font-semibold text-ink" : "border-transparent text-ink-dim hover:text-ink"
          }`}
        >
          收藏夹
        </button>
      </nav>
      <form
        role="search"
        onSubmit={(e) => {
          e.preventDefault();
          if (text.trim()) onSearch(text.trim());
        }}
        className="flex h-10 min-w-0 flex-[1_1_260px] items-center gap-2 rounded-lg border border-border bg-control px-3 text-ink-dim focus-within:border-accent"
      >
        <Search className="size-4" aria-hidden="true" />
        <input
          type="search"
          value={text}
          onChange={(e) => setText(e.target.value)}
          aria-label="搜索"
          placeholder="中文、日文、英文、罗马字都能搜，也能搜编号 123456"
          className="min-w-0 flex-1 bg-transparent text-ink outline-none placeholder:text-ink-dim/60"
        />
      </form>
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
