/**
 * 存在数据库里的设置（后端的 setting 表），例如阅读器用单页还是双页、首页随机推荐几部。
 *
 *     const [reader, setReader] = useSetting("reader", { mode: "single", fit: "height" });
 *
 * - 第一次用到时向后端读一次全部设置，之后都从内存拿
 * - 存的值和默认值合并：以后默认值加了新字段，旧的设置照样能用
 * - 改了马上更新画面，同时存回后端
 */
import { useCallback, useEffect, useRef, useState } from "react";
import { api } from "./api";

let cache: Record<string, unknown> | null = null;
let loading: Promise<Record<string, unknown>> | null = null;

function loadAll(): Promise<Record<string, unknown>> {
  loading ??= api.getSettings().then(
    (all) => (cache = all),
    () => (cache = {}), // 读不到就当没存过，用默认值
  );
  return loading;
}

function merge<T extends object>(defaults: T, stored: unknown): T {
  return stored && typeof stored === "object" ? { ...defaults, ...(stored as Partial<T>) } : defaults;
}

export function useSetting<T extends object>(key: string, defaults: T): [T, (patch: Partial<T>) => void, boolean] {
  const [value, setValue] = useState<T>(() => merge(defaults, cache?.[key]));
  const [ready, setReady] = useState(cache !== null);

  useEffect(() => {
    if (cache !== null) return;
    let alive = true;
    void loadAll().then((all) => {
      if (!alive) return;
      setValue(merge(defaults, all[key]));
      setReady(true);
    });
    return () => {
      alive = false;
    };
    // defaults 是每次重画都新建的物件，不放进依赖（只在第一次载入时用）
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key]);

  // 最新的值另外放一份在 ref 里：update 算新值要用，但不想让 update 每次重画都变
  const latest = useRef(value);
  latest.current = value;

  const update = useCallback(
    (patch: Partial<T>) => {
      const next = { ...latest.current, ...patch };
      latest.current = next;
      cache = { ...(cache ?? {}), [key]: next };
      setValue(next);
      void api.setSetting(key, next).catch(console.error);
    },
    [key],
  );

  return [value, update, ready];
}
