import { ChevronLeft, ChevronRight } from "lucide-react";

/** 要显示哪些页码：头尾 + 当前页前后两页，中间断开的地方放「…」 */
function pageList(current: number, last: number): (number | "gap")[] {
  const keep = new Set([1, last, current - 2, current - 1, current, current + 1, current + 2]);
  const pages = [...keep].filter((n) => n >= 1 && n <= last).sort((a, b) => a - b);
  const out: (number | "gap")[] = [];
  pages.forEach((n, i) => {
    const prev = pages[i - 1];
    if (prev !== undefined && n - prev > 1) out.push("gap");
    out.push(n);
  });
  return out;
}

/** 分页（设计稿网格底下那排） */
export default function Pagination(props: { page: number; last: number; onPage: (page: number) => void }): React.JSX.Element | null {
  const { page, last, onPage } = props;
  if (last <= 1) return null;
  const base = "min-w-10 h-10 rounded-lg px-2 disabled:opacity-30";
  return (
    <nav aria-label="分页" className="mt-7 flex justify-center gap-1.5">
      <button type="button" disabled={page <= 1} onClick={() => onPage(page - 1)} aria-label="上一页" className={`${base} bg-control`}>
        <ChevronLeft className="mx-auto size-4" aria-hidden="true" />
      </button>
      {pageList(page, last).map((n, i) =>
        n === "gap" ? (
          <span key={`gap-${i}`} className="px-1 py-2.5 text-ink-dim">
            …
          </span>
        ) : (
          <button
            key={n}
            type="button"
            onClick={() => onPage(n)}
            aria-current={n === page ? "page" : undefined}
            className={`${base} ${n === page ? "bg-accent font-semibold text-white" : "bg-control text-[#bfbfbf] hover:bg-border"}`}
          >
            {n}
          </button>
        ),
      )}
      <button type="button" disabled={page >= last} onClick={() => onPage(page + 1)} aria-label="下一页" className={`${base} bg-control`}>
        <ChevronRight className="mx-auto size-4" aria-hidden="true" />
      </button>
    </nav>
  );
}
