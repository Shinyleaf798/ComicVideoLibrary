import { useEffect, useRef } from "react";
import { X } from "lucide-react";

/**
 * 盖在页面上面的窗口（从 ModShelf 搬过来，只改了高度和配色变量）。
 * - Esc 关闭、点外面的暗色区域也关闭（点窗口里面不会）
 * - 层级 z-40；窗口里再弹确认框用 z-50
 */
export default function Modal(props: {
  children: React.ReactNode;
  onClose: () => void;
  /** 给关闭按钮和读屏软件用的中文名称 */
  label: string;
  maxWidth?: string;
}): React.JSX.Element {
  const { children, onClose, label, maxWidth = "max-w-2xl" } = props;
  const closeRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    closeRef.current?.focus();
    const onKeyDown = (event: KeyboardEvent): void => {
      if (event.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [onClose]);

  return (
    <div
      className="fixed inset-0 z-40 flex items-center justify-center bg-black/70 p-6"
      onMouseDown={(event) => {
        // 只有点在暗色区域本身才关：从窗口里面开始拖动不算
        if (event.target === event.currentTarget) onClose();
      }}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-label={label}
        className={`relative flex max-h-[86vh] w-full ${maxWidth} flex-col overflow-hidden rounded-xl border border-border bg-panel shadow-2xl`}
      >
        <button
          ref={closeRef}
          type="button"
          onClick={onClose}
          aria-label={`关闭${label}`}
          title="关闭（Esc）"
          className="absolute top-3 right-3 z-10 rounded-lg p-1.5 text-ink-dim hover:bg-control hover:text-ink"
        >
          <X className="size-4" aria-hidden="true" />
        </button>
        {children}
      </div>
    </div>
  );
}
