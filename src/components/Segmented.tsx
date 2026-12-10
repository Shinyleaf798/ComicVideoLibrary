import { useLayoutEffect, useRef, useState } from "react";

/**
 * 分段按钮（最新添加 / 最常打开 / 标题、5 部 / 10 部、单页 / 双页 / 条漫……），全软件共用。
 *
 * 选中的那块底色会**滑过去**，不是直接跳：底色是一个独立的方块，
 * 量出选中那个按钮的位置和宽度，用 CSS transition 移过去。
 */
export default function Segmented<T extends string | number>(props: {
  options: readonly (readonly [T, React.ReactNode])[];
  value: T;
  onChange: (value: T) => void;
  /** 大小：sm = 阅读器顶栏那种小的 */
  size?: "sm" | "md";
  /** 给读屏软件的名称 */
  label?: string;
  /** 填满整行，每个选项平分宽度（例如标签页的「漫画 / 视频」） */
  fill?: boolean;
  className?: string;
}): React.JSX.Element {
  const { options, value, onChange, size = "md", label, fill = false, className = "" } = props;
  const containerRef = useRef<HTMLDivElement>(null);
  const buttonRefs = useRef(new Map<T, HTMLButtonElement>());
  const [pill, setPill] = useState<{ left: number; width: number } | null>(null);
  // 第一次画的时候直接放到位，不要从左边滑进来
  const [animate, setAnimate] = useState(false);

  // 选项常常是每次重画都新建的阵列，所以只看「有哪些值」，不看阵列本身
  const optionKey = options.map(([v]) => String(v)).join("|");

  // 量选中按钮的位置（选项变了、字体载入、容器大小变了都要重量）
  useLayoutEffect(() => {
    const measure = (): void => {
      const button = buttonRefs.current.get(value);
      const next = button ? { left: button.offsetLeft, width: button.offsetWidth } : null;
      // 位置没变就不更新，免得多重画
      setPill((prev) => (prev && next && prev.left === next.left && prev.width === next.width ? prev : next));
    };
    measure();
    const observer = new ResizeObserver(measure);
    if (containerRef.current) observer.observe(containerRef.current);
    return () => observer.disconnect();
  }, [value, optionKey]);

  useLayoutEffect(() => {
    if (pill && !animate) requestAnimationFrame(() => setAnimate(true));
  }, [pill, animate]);

  const pad = size === "sm" ? "px-2.5 py-1.5 text-xs" : "px-3 py-1.5 text-[13px]";
  return (
    <div
      ref={containerRef}
      role="group"
      aria-label={label}
      className={`relative flex gap-0.5 rounded-lg bg-control p-[3px] ${fill ? "w-full" : ""} ${className}`}
    >
      {pill && (
        <span
          aria-hidden="true"
          className={`absolute top-[3px] bottom-[3px] rounded-md bg-border ${
            animate ? "transition-[left,width] duration-200 ease-out" : ""
          }`}
          style={{ left: pill.left, width: pill.width }}
        />
      )}
      {options.map(([v, text]) => (
        <button
          key={String(v)}
          ref={(el) => {
            if (el) buttonRefs.current.set(v, el);
            else buttonRefs.current.delete(v);
          }}
          type="button"
          onClick={() => onChange(v)}
          aria-pressed={value === v}
          className={`relative rounded-md whitespace-nowrap transition-colors duration-200 ${pad} ${fill ? "flex-1 text-center" : ""} ${
            value === v ? "text-ink" : "text-ink-dim hover:text-ink"
          }`}
        >
          {text}
        </button>
      ))}
    </div>
  );
}
