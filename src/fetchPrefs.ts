/**
 * 资料抓取的设置（请求间隔、跳过清单）。存在后端 setting 的 `fetch`。
 * 预设值（例如预设的跳过清单）只写在后端 fetch.rs，所以第一次从后端拿，改了再存回去。
 */
import { useCallback, useEffect, useState } from "react";
import { api, type FetchPrefs } from "./api";

let cache: FetchPrefs | null = null;

export function useFetchPrefs(): [FetchPrefs | null, (patch: Partial<FetchPrefs>) => void] {
  const [prefs, setPrefs] = useState<FetchPrefs | null>(cache);
  useEffect(() => {
    if (cache) return;
    api.getFetchPrefs().then((p) => {
      cache = p;
      setPrefs(p);
    }, console.error);
  }, []);
  const update = useCallback((patch: Partial<FetchPrefs>) => {
    const base = cache ?? { interval: 3, skipTags: [] };
    const next = { ...base, ...patch, interval: Math.max(3, patch.interval ?? base.interval) };
    cache = next;
    setPrefs(next);
    void api.setSetting("fetch", next).catch(console.error);
  }, []);
  return [prefs, update];
}

/** 把一个 tag 加进跳过清单（「以后都跳过这个」） */
export function skipTagForever(prefs: FetchPrefs | null, update: (p: Partial<FetchPrefs>) => void, name: string): void {
  const list = prefs?.skipTags ?? [];
  if (!list.some((t) => t.toLowerCase() === name.toLowerCase())) update({ skipTags: [...list, name] });
}
