import { useEffect, useState } from "react";
import { BookOpen, ChevronDown, ChevronUp, Film, Keyboard, Plus, RefreshCw, RotateCcw, Tags, Undo2, X } from "lucide-react";
import { api, errorText, media, type AppInfo, type ItemSummary, type Kind, type LibraryDir } from "../api";
import { formatDate } from "../format";
import {
  ACTION_GROUPS,
  ALL_ACTIONS,
  DEFAULT_KEYS,
  SCOPE_OF,
  MAX_KEYS,
  keyLabel,
  keyName,
  useKeyMap,
  type ActionId,
  type KeyMap,
} from "../keys";
import { useFetchPrefs } from "../fetchPrefs";
import { LANG_LABEL, useNameOrder, useTitlePrefs } from "../names";
import { useSetting } from "../settings";
import Segmented from "./Segmented";
import { DEFAULT_HOME, type HomePrefs } from "./HomeSections";
import { DIRS, FITS, HIDE_DELAYS, MODES, hideDelayLabel, useReaderPrefs, type ClickZones } from "./MangaReader";

/**
 * 设置页（设计稿 Settings.dc.html）。现在有：媒体库文件夹（含从文件夹名生成标签）、显示（含名称显示顺序）、
 * 阅读器、快捷键、程序信息。资料抓取（M6）、备份与导出 / 缓存（M7）之后加。
 * 每一项改了马上生效、马上存，没有「保存」按钮。
 */
export default function SettingsPage(props: {
  dirs: LibraryDir[];
  scanning: boolean;
  onAddDir: () => void;
}): React.JSX.Element {
  const { dirs, scanning, onAddDir } = props;
  return (
    <main className="mx-auto flex max-w-[900px] flex-col gap-6 px-10 pt-7 pb-16">
      <h1 className="text-[22px] font-bold">设置</h1>
      <LibrarySection dirs={dirs} scanning={scanning} onAddDir={onAddDir} />
      <DisplaySection />
      <ReaderSection />
      <KeysSection />
      <FetchSection />
      <HiddenSection />
      <InfoSection />
    </main>
  );
}

// ---------------------------------------------------------------- 共用的小零件

function Section(props: { title: string; action?: React.ReactNode; children: React.ReactNode }): React.JSX.Element {
  return (
    <section className="rounded-xl border border-control bg-panel p-5">
      <div className="mb-4 flex items-center justify-between gap-3">
        <h2 className="text-base font-bold">{props.title}</h2>
        {props.action}
      </div>
      <div className="flex flex-col gap-4">{props.children}</div>
    </section>
  );
}

/** 一行设置：左边名称（和说明），右边控件 */
function Row(props: { label: string; hint?: string; children: React.ReactNode }): React.JSX.Element {
  return (
    <div className="flex items-center justify-between gap-6">
      <div className="min-w-0">
        <div>{props.label}</div>
        {props.hint && <div className="mt-0.5 text-xs text-ink-dim">{props.hint}</div>}
      </div>
      <div className="shrink-0">{props.children}</div>
    </div>
  );
}

function Toggle(props: { checked: boolean; onChange: (checked: boolean) => void; label: string }): React.JSX.Element {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={props.checked}
      aria-label={props.label}
      onClick={() => props.onChange(!props.checked)}
      className={`relative h-6 w-11 rounded-full transition-colors ${props.checked ? "bg-accent" : "bg-border"}`}
    >
      <span
        className={`absolute top-0.5 size-5 rounded-full bg-white transition-[left] ${props.checked ? "left-[22px]" : "left-0.5"}`}
      />
    </button>
  );
}

// ---------------------------------------------------------------- 媒体库文件夹

function LibrarySection(props: { dirs: LibraryDir[]; scanning: boolean; onAddDir: () => void }): React.JSX.Element {
  const { dirs, scanning, onAddDir } = props;
  const [error, setError] = useState<string | null>(null);
  const [tagResult, setTagResult] = useState<string | null>(null);
  const [tagging, setTagging] = useState<number | null>(null);

  const importTags = async (dir: LibraryDir): Promise<void> => {
    setTagging(dir.id);
    setError(null);
    try {
      const r = await api.importFolderTags(dir.id);
      setTagResult(
        `${dir.path}：看了 ${r.items} 部，新建 ${r.entitiesCreated} 个作者 / 系列 / 标签，` +
          `加上 ${r.linksAdded} 个标签，记下 ${r.sourcesAdded} 个 nhentai 编号`,
      );
    } catch (e) {
      setError(errorText(e));
    } finally {
      setTagging(null);
    }
  };
  return (
    <Section
      title="媒体库文件夹"
      action={
        <button
          type="button"
          onClick={onAddDir}
          className="flex h-9 items-center gap-1.5 rounded-lg bg-accent px-3.5 text-[13px] font-semibold text-white hover:brightness-110"
        >
          <Plus className="size-4" aria-hidden="true" />
          添加目录
        </button>
      }
    >
      {dirs.length === 0 && <p className="text-ink-dim">还没有加入任何文件夹。</p>}
      {dirs.map((dir) => (
        <div key={dir.id} className="flex items-center gap-3">
          <span className={`size-2 shrink-0 rounded-full ${dir.online ? "bg-online" : "bg-marker"}`} />
          <div className="min-w-0 flex-1">
            <div className="truncate" title={dir.path}>
              {dir.volumeLabel} · {dir.path}
            </div>
            <div className="text-xs text-ink-dim">
              {dir.kind === "manga" ? "漫画" : "视频"} · {dir.itemCount} 部
              {dir.missingCount > 0 && (
                <span className="text-marker" title="扫描时找不到文件：首页、搜索都不显示；之后扫到同一个文件会自动回来，资料都在">
                  {" "}
                  · {dir.missingCount} 部找不到文件（已从列表拿掉）
                </span>
              )}
              {" · "}上次扫描 {formatDate(dir.lastScanAt)}
              {!dir.online && <span className="text-marker"> · 离线，可以照常浏览，打开文件时才需要连接</span>}
            </div>
          </div>
          {dir.kind === "manga" && (
            <button
              type="button"
              disabled={tagging != null}
              onClick={() => void importTags(dir)}
              title="按旧的分类文件夹（作者系列 / 动漫系列 / 标签系列）加上作者、系列、角色、标签，作品名开头的编号记成 nhentai 编号。只读路径，不动文件；可以重复按"
              className="flex items-center gap-1.5 rounded-lg border border-border px-3 py-1.5 text-xs enabled:hover:bg-control disabled:opacity-40"
            >
              <Tags className="size-3.5" aria-hidden="true" />
              {tagging === dir.id ? "生成中…" : "从文件夹名生成标签"}
            </button>
          )}
          <button
            type="button"
            disabled={scanning || !dir.online}
            onClick={() => api.rescanLibraryDir(dir.id).catch((e: unknown) => setError(errorText(e)))}
            className="flex items-center gap-1.5 rounded-lg border border-border px-3 py-1.5 text-xs enabled:hover:bg-control disabled:opacity-40"
          >
            <RefreshCw className={`size-3.5 ${dir.scanning ? "animate-spin" : ""}`} aria-hidden="true" />
            {dir.scanning ? "扫描中" : "重新扫描"}
          </button>
        </div>
      ))}
      {tagResult && <p className="rounded-lg bg-[#16261b] px-3 py-2 text-[13px] text-online">{tagResult}</p>}
      {error && <p className="text-accent-hover">{error}</p>}
    </Section>
  );
}

// ---------------------------------------------------------------- 显示

function DisplaySection(): React.JSX.Element {
  const [home, setHome] = useSetting<HomePrefs>("home", DEFAULT_HOME);
  const [order, setOrder] = useNameOrder();
  const [titlePrefs, setTitlePrefs] = useTitlePrefs();
  const move = (index: number, delta: -1 | 1): void => {
    const next = [...order];
    const [lang] = next.splice(index, 1);
    if (lang) next.splice(index + delta, 0, lang);
    setOrder(next);
  };
  return (
    <Section title="显示">
      <Row label="作品标题语言" hint="作品的大标题和卡片上的名字先用哪个语言；这部没有就照下面的「名称显示顺序」往下找">
        <Segmented
          options={[
            ["ja-Latn", "罗马字"],
            ["ja", "日文"],
            ["zh", "中文"],
          ]}
          value={titlePrefs.titleLang}
          onChange={(titleLang) => setTitlePrefs({ titleLang })}
        />
      </Row>
      <Row label="作品标题样式" hint="完整：照网站，带 [社团 (作者)]、[中国翻訳]、[DL版]；简短：只留作品名">
        <Segmented
          options={[
            ["full", "完整"],
            ["short", "简短"],
          ]}
          value={titlePrefs.titleStyle}
          onChange={(titleStyle) => setTitlePrefs({ titleStyle })}
        />
      </Row>
      <Row label="名称显示顺序" hint="一个名称有好几种语言时先显示哪种；排第一的没有就往下退（像 nhentai 就是罗马字优先）">
        <ol className="flex flex-col gap-1">
          {order.map((lang, i) => (
            <li key={lang} className="flex items-center gap-2 rounded-md bg-control px-2.5 py-1 text-[13px]">
              <span className="w-4 text-ink-dim">{i + 1}</span>
              <span className="w-14">{LANG_LABEL[lang]}</span>
              <button
                type="button"
                disabled={i === 0}
                onClick={() => move(i, -1)}
                aria-label={`把${LANG_LABEL[lang]}往前移`}
                className="rounded p-0.5 text-ink-dim enabled:hover:bg-border enabled:hover:text-ink disabled:opacity-20"
              >
                <ChevronUp className="size-4" aria-hidden="true" />
              </button>
              <button
                type="button"
                disabled={i === order.length - 1}
                onClick={() => move(i, 1)}
                aria-label={`把${LANG_LABEL[lang]}往后移`}
                className="rounded p-0.5 text-ink-dim enabled:hover:bg-border enabled:hover:text-ink disabled:opacity-20"
              >
                <ChevronDown className="size-4" aria-hidden="true" />
              </button>
            </li>
          ))}
        </ol>
      </Row>
      <Row label="首页随机推荐数量">
        <Segmented
          options={[
            [5, "5 部"],
            [10, "10 部"],
          ]}
          value={home.randomCount}
          onChange={(n) => setHome({ randomCount: n })}
        />
      </Row>
      <Row label="首页显示「继续阅读 / 继续观看」" hint="看到一半的漫画、视频显示在首页最上面">
        <Toggle label="首页显示继续阅读" checked={home.showContinue} onChange={(v) => setHome({ showContinue: v })} />
      </Row>
    </Section>
  );
}

// ---------------------------------------------------------------- 阅读器

function ReaderSection(): React.JSX.Element {
  const [reader, setReader] = useReaderPrefs();
  const select = "h-9 rounded-lg border border-border bg-control px-2.5 text-[13px] outline-none";
  return (
    <Section title="漫画阅读器">
      <Row label="阅读模式" hint="在阅读器顶栏也能切换，会记住上次用的">
        <Segmented options={MODES} value={reader.mode} onChange={(mode) => setReader({ mode })} />
      </Row>
      <Row label="缩放方式">
        <Segmented options={FITS} value={reader.fit} onChange={(fit) => setReader({ fit })} />
      </Row>
      <Row label="默认阅读方向" hint="在阅读器里切换过方向的漫画会各自记住，不受这里影响">
        <Segmented options={DIRS} value={reader.defaultDirection} onChange={(defaultDirection) => setReader({ defaultDirection })} />
      </Row>
      <Row label="点画面翻页" hint="点画面左半边 / 右半边翻页（跟着阅读方向）">
        <Segmented<ClickZones>
          options={[
            ["halves", "左半边 / 右半边"],
            ["off", "关闭"],
          ]}
          value={reader.clickZones}
          onChange={(clickZones) => setReader({ clickZones })}
        />
      </Row>
      <Row label="工具栏收起延迟" hint="鼠标离开阅读器的顶栏 / 底栏后，过几秒才收起">
        <select
          value={reader.hideDelay}
          onChange={(e) => setReader({ hideDelay: Number(e.target.value) })}
          aria-label="工具栏收起延迟"
          className={select}
        >
          {HIDE_DELAYS.map((n) => (
            <option key={n} value={n}>
              {hideDelayLabel(n)}
            </option>
          ))}
        </select>
      </Row>
      <Row label="预载接下来几页" hint="HDD 比较慢时多预载几页，翻页就不用等">
        <select
          value={reader.preload}
          onChange={(e) => setReader({ preload: Number(e.target.value) })}
          aria-label="预载页数"
          className={select}
        >
          {[0, 1, 2, 3, 5].map((n) => (
            <option key={n} value={n}>
              {n === 0 ? "不预载" : `${n} 页`}
            </option>
          ))}
        </select>
      </Row>
      <Row label="捲动快捷键一次捲多少" hint="放大后、适合宽度或条漫时用">
        <select
          value={reader.scrollStep}
          onChange={(e) => setReader({ scrollStep: Number(e.target.value) })}
          aria-label="捲动距离"
          className={select}
        >
          {[0.3, 0.6, 0.9].map((n) => (
            <option key={n} value={n}>
              画面的 {Math.round(n * 100)}%
            </option>
          ))}
        </select>
      </Row>
    </Section>
  );
}

// ---------------------------------------------------------------- 快捷键

function KeysSection(): React.JSX.Element {
  const [keyMap, setKeyMap] = useKeyMap();
  /** 正在等哪个动作的新按键 */
  const [recording, setRecording] = useState<ActionId | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  // 录键：下一个按下的键就是新的快捷键（用 capture，抢在其他快捷键之前）
  useEffect(() => {
    if (!recording) return;
    const onKey = (event: KeyboardEvent): void => {
      const name = keyName(event);
      if (!name) return; // 只按了 Shift 之类的修饰键：继续等
      event.preventDefault();
      event.stopPropagation();
      setKeyMap(assignKey(keyMap, recording, name, setNotice));
      setRecording(null);
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [recording, keyMap, setKeyMap]);

  const remove = (action: ActionId, name: string): void =>
    setKeyMap({ [action]: (keyMap[action] ?? []).filter((k) => k !== name) });

  return (
    <Section
      title="快捷键"
      action={
        <button
          type="button"
          onClick={() => {
            setKeyMap(DEFAULT_KEYS);
            setNotice("已经全部恢复成默认按键");
          }}
          className="flex h-9 items-center gap-1.5 rounded-lg border border-border px-3 text-[13px] hover:bg-control"
        >
          <RotateCcw className="size-3.5" aria-hidden="true" />
          全部恢复默认
        </button>
      }
    >
      <p className="text-xs text-ink-dim">
        每个动作最多 {MAX_KEYS} 个按键。点「＋」后按下想用的键，会加在后面（原有的保留）；
        那个键如果已经给了同一组的别的动作，会从那边移过来。
        阅读器和播放器可以用同一个键。焦点在输入框里时快捷键全部停用。
      </p>
      {notice && <p className="rounded-lg bg-selected px-3 py-2 text-[13px] text-accent-hover">{notice}</p>}
      {ACTION_GROUPS.map((group) => (
        <div key={group.title}>
          <h3 className="mb-2 text-[13px] font-semibold text-ink-dim">{group.title}</h3>
          <div className="divide-y divide-control rounded-lg border border-control">
            {group.actions.map((action) => {
              const keys = keyMap[action.id] ?? [];
              const isDefault = sameKeys(keys, action.defaults);
              return (
                <div key={action.id} className="flex items-center gap-4 px-3.5 py-2.5">
                  <div className="w-44 shrink-0">
                    <div className="text-[13px]">{action.label}</div>
                    {action.hint && <div className="text-[11px] text-ink-dim">{action.hint}</div>}
                  </div>
                  <div className="flex flex-1 flex-wrap items-center gap-1.5">
                    {keys.map((name) => (
                      <span
                        key={name}
                        className="flex items-center gap-1 rounded-md border border-[#5c2a36] bg-[#3d1f27] py-0.5 pr-1 pl-2 font-mono text-xs text-accent-hover"
                      >
                        {keyLabel(name)}
                        <button
                          type="button"
                          onClick={() => remove(action.id, name)}
                          aria-label={`移除 ${keyLabel(name)}`}
                          className="rounded p-0.5 hover:bg-selected"
                        >
                          <X className="size-3" aria-hidden="true" />
                        </button>
                      </span>
                    ))}
                    {keys.length === 0 && <span className="text-xs text-ink-dim">没有按键</span>}
                    {recording === action.id ? (
                      <span className="flex items-center gap-2 text-xs text-marker">
                        <Keyboard className="size-3.5" aria-hidden="true" />
                        请按下按键…
                        <button type="button" onClick={() => setRecording(null)} className="text-ink-dim underline">
                          取消
                        </button>
                      </span>
                    ) : (
                      <button
                        type="button"
                        disabled={keys.length >= MAX_KEYS}
                        onClick={() => {
                          setNotice(null);
                          setRecording(action.id);
                        }}
                        aria-label={`给「${action.label}」加按键`}
                        title={keys.length >= MAX_KEYS ? `最多 ${MAX_KEYS} 个，先删掉一个` : "加一个按键（原有的会保留）"}
                        className="rounded-md border border-dashed border-border px-2 py-0.5 text-xs text-ink-dim enabled:hover:text-ink disabled:opacity-30"
                      >
                        ＋
                      </button>
                    )}
                  </div>
                  <button
                    type="button"
                    disabled={isDefault}
                    onClick={() => setKeyMap({ [action.id]: action.defaults })}
                    title={`恢复默认：${action.defaults.map(keyLabel).join(" / ")}`}
                    className="text-xs text-ink-dim enabled:hover:text-ink disabled:opacity-0"
                  >
                    恢复默认
                  </button>
                </div>
              );
            })}
          </div>
        </div>
      ))}
    </Section>
  );
}

function sameKeys(a: string[], b: string[]): boolean {
  return a.length === b.length && a.every((k, i) => k === b[i]);
}

/**
 * 把 `name` **加到** `action` 上（原有的按键都保留）：
 * - 这个动作已经有这个键 → 什么都不变
 * - 这个动作已经满了 → 什么都不变，提示先删掉一个（不会默默覆盖）
 * - 同一组里别的动作用了这个键 → 从那边拿掉（同一组里一个键只能做一件事）
 */
function assignKey(map: KeyMap, action: ActionId, name: string, notify: (text: string) => void): Partial<KeyMap> {
  const current = map[action] ?? [];
  if (current.includes(name)) {
    notify(`「${keyLabel(name)}」本来就在这里了`);
    return {};
  }
  if (current.length >= MAX_KEYS) {
    notify(`每个动作最多 ${MAX_KEYS} 个按键，先删掉一个再加`);
    return {};
  }
  const patch: Partial<KeyMap> = {};
  // 只在同一组里找冲突：阅读器和播放器可以用同一个键
  for (const other of ALL_ACTIONS) {
    if (other.id !== action && SCOPE_OF[other.id] === SCOPE_OF[action] && (map[other.id] ?? []).includes(name)) {
      patch[other.id] = (map[other.id] ?? []).filter((k) => k !== name);
      notify(`「${keyLabel(name)}」原本是「${other.label}」的按键，已经移过来了`);
    }
  }
  patch[action] = [...current, name];
  return patch;
}

// ---------------------------------------------------------------- 资料抓取

function FetchSection(): React.JSX.Element {
  const [prefs, update] = useFetchPrefs();
  const [text, setText] = useState("");
  const add = (): void => {
    const name = text.trim().toLowerCase();
    if (name && prefs && !prefs.skipTags.some((t) => t.toLowerCase() === name)) update({ skipTags: [...prefs.skipTags, name] });
    setText("");
  };
  return (
    <Section title="资料抓取">
      <p className="text-xs text-ink-dim">
        现在支持 nhentai：按编号抓标题、作者（社团也算作者）、作品、角色、标签。只抓库里已经有的作品；语言和分类不要。
      </p>
      <Row label="两次请求之间至少隔" hint="太快会被网站挡；最少 3 秒">
        <Segmented
          options={[
            [3, "3 秒"],
            [5, "5 秒"],
            [10, "10 秒"],
          ]}
          value={prefs?.interval ?? 3}
          onChange={(interval) => update({ interval })}
        />
      </Row>
      <div>
        <div>跳过清单</div>
        <div className="mt-0.5 mb-2 text-xs text-ink-dim">
          抓到这些 tag 也不要（nhentai 的英文原名）。抓资料时可以按「以后都跳过」加进来，批量抓完也会让你挑。
        </div>
        <div className="flex flex-wrap gap-1.5">
          {(prefs?.skipTags ?? []).map((t) => (
            <span key={t} className="flex items-center gap-1 rounded-md bg-control py-0.5 pr-1 pl-2 text-[13px]">
              {t}
              <button
                type="button"
                onClick={() => prefs && update({ skipTags: prefs.skipTags.filter((x) => x !== t) })}
                aria-label={`不再跳过 ${t}`}
                className="rounded p-0.5 text-ink-dim hover:bg-border hover:text-ink"
              >
                <X className="size-3" aria-hidden="true" />
              </button>
            </span>
          ))}
          <input
            value={text}
            onChange={(e) => setText(e.target.value)}
            onKeyDown={(e) => e.key === "Enter" && add()}
            placeholder="打 tag 名按 Enter 加进来"
            aria-label="加进跳过清单"
            className="h-7 w-48 rounded-md border border-dashed border-border bg-transparent px-2 text-[13px] outline-none focus:border-solid focus:border-accent"
          />
        </div>
      </div>
    </Section>
  );
}

// ---------------------------------------------------------------- 程序信息

function InfoSection(): React.JSX.Element {
  const [info, setInfo] = useState<AppInfo | null>(null);
  useEffect(() => {
    api.getAppInfo().then(setInfo, console.error);
  }, []);
  if (!info) return <Section title="程序信息">载入中…</Section>;
  const rows: [string, string | null, string?][] = [
    ["版本", info.version],
    ["资料目录", info.dataDir, "数据库和缩略图都在这里（本机 SSD），硬盘拔掉也能浏览"],
    ["ffmpeg", info.ffmpeg, "截视频缩略图"],
    ["ffprobe", info.ffprobe, "读视频时长、分辨率"],
    ["mpv", info.mpv, "外部播放器"],
  ];
  return (
    <Section title="程序信息">
      <dl className="grid grid-cols-[96px_1fr] gap-x-4 gap-y-2.5 text-[13px]">
        {rows.map(([label, value, hint]) => (
          <div key={label} className="contents">
            <dt className="text-ink-dim">{label}</dt>
            <dd className="min-w-0 break-all">
              {value ?? <span className="text-marker">找不到（请装到 G:\Programming 或加进 PATH）</span>}
              {hint && <div className="text-xs text-ink-dim">{hint}</div>}
            </dd>
          </div>
        ))}
      </dl>
    </Section>
  );
}

// ---------------------------------------------------------------- 已移除的作品

/** 「从库里移除」的作品：列出来、可以放回库里（硬盘上的文件本来就没动） */
function HiddenSection(): React.JSX.Element {
  const [kind, setKind] = useState<Kind>("manga");
  const [items, setItems] = useState<(ItemSummary & { location: string })[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  useEffect(() => {
    setItems(null);
    api.listHiddenItems(kind).then(setItems, (e: unknown) => setError(errorText(e)));
  }, [kind]);

  const restore = (ids: number[]): void => {
    setError(null);
    api.unhideItems(ids).then(
      (n) => {
        setItems((list) => list?.filter((it) => !ids.includes(it.id)) ?? null);
        setNotice(`已经恢复 ${n} 部，回到首页就看得到`);
      },
      (e: unknown) => setError(errorText(e)),
    );
  };

  return (
    <Section
      title="已移除的作品"
      action={
        items && items.length > 1 ? (
          <button
            type="button"
            onClick={() => restore(items.map((it) => it.id))}
            className="flex h-8 items-center gap-1.5 rounded-lg border border-border px-3 text-[13px] hover:bg-control"
          >
            <Undo2 className="size-3.5" aria-hidden="true" />
            全部恢复（{items.length}）
          </button>
        ) : undefined
      }
    >
      <p className="text-xs text-ink-dim">
        在首页「多选编辑 → 从库里移除」的作品。硬盘上的文件没有动，重新扫描也不会自己跑回来；在这里恢复，标签、进度、资料都还在。
      </p>
      <div>
        <Segmented
          options={[
            ["manga", "漫画"],
            ["video", "视频"],
          ]}
          value={kind}
          onChange={(k) => {
            setNotice(null);
            setKind(k);
          }}
        />
      </div>
      {error && <p className="text-[13px] text-accent">{error}</p>}
      {notice && <p className="text-[13px] text-ink-dim">{notice}</p>}
      {items === null ? (
        <p className="text-[13px] text-ink-dim">读取中…</p>
      ) : items.length === 0 ? (
        <p className="text-[13px] text-ink-dim">没有已移除的{kind === "manga" ? "漫画" : "视频"}。</p>
      ) : (
        <ul className="flex max-h-[420px] flex-col gap-1.5 overflow-y-auto pr-1">
          {items.map((it) => {
            const Icon = it.kind === "manga" ? BookOpen : Film;
            return (
              <li key={it.id} className="flex items-center gap-3 rounded-lg bg-control px-2.5 py-2">
                <span
                  className={`relative shrink-0 overflow-hidden rounded bg-border ${
                    it.kind === "manga" ? "aspect-[1/1.414] w-9" : "aspect-video w-16"
                  }`}
                >
                  {it.hasThumb ? (
                    <img src={media.thumb(it.id)} alt="" loading="lazy" className="size-full object-contain" />
                  ) : (
                    <Icon className="absolute top-1/2 left-1/2 size-4 -translate-1/2 text-white/30" aria-hidden="true" />
                  )}
                </span>
                <span className="min-w-0 flex-1">
                  <span className="block truncate text-[13px]">{it.title}</span>
                  <span className="block truncate text-[11px] text-ink-dim" title={it.location}>
                    {it.location}
                    {it.missing && "（找不到文件）"}
                  </span>
                </span>
                <button
                  type="button"
                  onClick={() => restore([it.id])}
                  className="flex h-8 shrink-0 items-center gap-1.5 rounded-lg border border-border px-3 text-[13px] hover:bg-panel"
                >
                  <Undo2 className="size-3.5" aria-hidden="true" />
                  恢复
                </button>
              </li>
            );
          })}
        </ul>
      )}
    </Section>
  );
}
