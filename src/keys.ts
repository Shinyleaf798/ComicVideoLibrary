/**
 * 可以自己设定的快捷键。
 *
 * - 每个「动作」可以绑最多 2 个键（例如「左边翻页」= ← 或 A）
 * - 存在设置的 `keys` 里：{ 动作: ["ArrowLeft", "A"] }；没存过的动作用默认值
 * - 一个键只能属于一个动作：设定时如果别的动作已经用了，会从那边拿掉
 * - 焦点在输入框里时全部停用（交接说明的快捷键规则），由 `typingIn` 判断
 *
 * 以后视频（M3）的快捷键也加在 ACTIONS 里，设置页会自动列出来。
 */
import { useSetting } from "./settings";

export type ActionId =
  | "pageLeft"
  | "pageRight"
  | "pageNext"
  | "pagePrev"
  | "scrollUp"
  | "scrollDown"
  | "zoomIn"
  | "zoomOut"
  | "fullscreen"
  | "close";

export interface ActionInfo {
  id: ActionId;
  label: string;
  /** 补充说明（设置页上显示） */
  hint?: string;
  defaults: string[];
}

/** 一个键最多绑几个 */
export const MAX_KEYS = 2;

export const ACTION_GROUPS: { title: string; actions: ActionInfo[] }[] = [
  {
    title: "漫画阅读器",
    actions: [
      { id: "pageLeft", label: "左边翻页", hint: "右→左时是下一页，左→右时是上一页", defaults: ["ArrowLeft", "A"] },
      { id: "pageRight", label: "右边翻页", hint: "右→左时是上一页，左→右时是下一页", defaults: ["ArrowRight", "D"] },
      { id: "pageNext", label: "下一页", hint: "不管阅读方向", defaults: ["Space"] },
      { id: "pagePrev", label: "上一页", hint: "不管阅读方向", defaults: ["Shift+Space"] },
      { id: "scrollUp", label: "向上捲动", hint: "放大或适合宽度、条漫时", defaults: ["ArrowUp", "W"] },
      { id: "scrollDown", label: "向下捲动", defaults: ["ArrowDown", "S"] },
      { id: "zoomIn", label: "放大", defaults: ["+", "="] },
      { id: "zoomOut", label: "缩小", hint: "最小回到 1.0×", defaults: ["-"] },
      { id: "fullscreen", label: "全屏", defaults: ["F"] },
      { id: "close", label: "关闭阅读器", hint: "全屏时先退出全屏", defaults: ["Escape"] },
    ],
  },
];

export const ALL_ACTIONS: ActionInfo[] = ACTION_GROUPS.flatMap((g) => g.actions);

export type KeyMap = Record<ActionId, string[]>;

export const DEFAULT_KEYS = Object.fromEntries(ALL_ACTIONS.map((a) => [a.id, a.defaults])) as KeyMap;

/**
 * 把键盘事件变成按键名称：字母一律大写（不管有没有开大写锁定）、空格叫 Space，
 * 有按 Shift / Ctrl / Alt 时加在前面（`Shift+Space`、`Ctrl+F`）。
 * 单独按下修饰键本身（只按 Shift）回传 null。
 */
export function keyName(event: KeyboardEvent): string | null {
  const { key } = event;
  if (["Shift", "Control", "Alt", "Meta", "CapsLock", "Dead", "Unidentified", "Process"].includes(key)) return null;
  let base = key === " " ? "Space" : key.length === 1 ? key.toUpperCase() : key;
  // 符号键本身就代表了 Shift（例如 + 是 Shift+=），所以不再加 Shift 前缀
  const isSymbol = key.length === 1 && !/[a-z0-9 ]/i.test(key);
  const mods = [event.ctrlKey && "Ctrl", event.altKey && "Alt", event.shiftKey && !isSymbol && "Shift"].filter(Boolean);
  if (base === "Esc") base = "Escape";
  return [...mods, base].join("+");
}

/** 设置页上显示的样子 */
export function keyLabel(name: string): string {
  const labels: Record<string, string> = {
    ArrowLeft: "←",
    ArrowRight: "→",
    ArrowUp: "↑",
    ArrowDown: "↓",
    Space: "空格",
    Escape: "Esc",
    Enter: "Enter",
  };
  return name
    .split("+")
    .map((part) => labels[part] ?? part)
    .join(" + ");
}

/** 焦点在输入框里时，快捷键全部停用（拉杆 range 除外：它不吃字母键） */
export function typingIn(target: EventTarget | null): boolean {
  return (
    target instanceof HTMLElement &&
    (target.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName)) &&
    !(target instanceof HTMLInputElement && target.type === "range")
  );
}

/** 现在的按键设定（存过的 + 没存过的用默认值） */
export function useKeyMap(): [KeyMap, (map: Partial<KeyMap>) => void] {
  const [map, setMap] = useSetting<KeyMap>("keys", DEFAULT_KEYS);
  return [map, setMap];
}

/** 这个按键名称对应哪个动作（没有就是 null） */
export function actionFor(map: KeyMap, name: string): ActionId | null {
  for (const action of ALL_ACTIONS) {
    if ((map[action.id] ?? []).includes(name)) return action.id;
  }
  return null;
}
