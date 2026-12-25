/** What stands where: the tiles on Home and the tabs. Only plain data, so it can be tested alone. */
export type Tab = "home" | "dev" | "music" | "clip" | "shelf";
/** Columns or rows a tile takes. Home has four columns. */
export type Span = 1 | 2 | 3 | 4;
/** Every tile there is: its name, its usual width, and for a tool the line under the name. */
export const catalog = {
  cpu: { name: "CPU", w: 1 }, mem: { name: "Memory", w: 1 }, disk: { name: "Storage", w: 1 }, net: { name: "Network", w: 2 },
  battery: { name: "Batteries", w: 1 }, weather: { name: "Weather", w: 1 }, world: { name: "World clock", w: 1 }, clock: { name: "Clock", w: 2 },
  usage: { name: "Claude limits", w: 2 }, music: { name: "Music", w: 2 }, next: { name: "Next event", w: 2 }, timer: { name: "Timer", w: 1 },
  note: { name: "Quick Note", w: 1, tool: "save a line" }, grab: { name: "Grab Text", w: 1, tool: "from screen" }, awake: { name: "Keep Awake", w: 1 },
  shot: { name: "Screenshot", w: 1, tool: "pick an area" }, mirror: { name: "Mirror", w: 1, tool: "camera" }, prompter: { name: "Prompter", w: 1, tool: "copied text" },
  speed: { name: "Speed Test", w: 1, tool: "15 seconds" }, dark: { name: "Light / Dark", w: 1, tool: "switch look" }, apps: { name: "Apps", w: 1, tool: "show all" },
  macs: { name: "Other Macs", w: 2 }, windows: { name: "Windows", w: 2 }, yard: { name: "Shipyard", w: 1 },
} as const satisfies Record<string, { name: string; w: Span; tool?: string }>;
export type TileId = keyof typeof catalog;
export type Item = { id: TileId; w: Span; h: Span };
export type Setup = { home: Item[]; tabs: Tab[]; gone: Tab[] };

const allTabs: Tab[] = ["home", "dev", "music", "clip", "shelf"];
const item = (id: TileId): Item => ({ id, w: catalog[id].w, h: 1 });
const span = (v: unknown, or: Span): Span => ([1, 2, 3, 4].includes(v as number) ? (v as Span) : or);
export const usual: Setup = { home: (["cpu", "mem", "disk", "weather", "music", "next", "timer", "note", "grab", "awake", "macs", "windows"] as TileId[]).map(item), tabs: allTabs, gone: [] };

/** Makes anything that was saved safe to show: no unknown names, nothing twice, Home always first to exist. */
export function clean(raw: unknown): Setup {
  const s = (raw && typeof raw === "object" ? raw : {}) as Partial<Record<keyof Setup, unknown>>;
  if (!Array.isArray(s.home) && !Array.isArray(s.tabs)) return usual;
  const seen = new Set<string>();
  const home = (Array.isArray(s.home) ? s.home : usual.home).flatMap((x): Item[] => {
    const id = x?.id as TileId;
    if (typeof id !== "string" || !Object.hasOwn(catalog, id) || seen.has(id)) return [];
    seen.add(id);
    return [{ id, w: span(x.w, catalog[id].w), h: span(x.h, 1) }];
  });
  const list = (v: unknown) => (Array.isArray(v) ? allTabs.filter((t) => v.includes(t)) : []);
  const gone: Tab[] = list(s.gone).filter((t) => t !== "home");
  const tabs = [...new Set(Array.isArray(s.tabs) ? (s.tabs as Tab[]) : [])].filter((t) => allTabs.includes(t) && !gone.includes(t));
  // A tab added by an update goes to its usual place, not to the end.
  allTabs.forEach((t, i) => { if (!tabs.includes(t) && !gone.includes(t)) tabs.splice(Math.min(i, tabs.length), 0, t); });
  return { home, tabs, gone };
}

/** Carries over what was chosen before there was one Home: the old tile list and the old tabs. */
export function fromOld(tiles: unknown, tabs: unknown): Setup {
  const t = (tabs && typeof tabs === "object" ? tabs : {}) as { order?: string[]; hidden?: string[] };
  const now = (list?: string[]) => (Array.isArray(list) ? list : []).map((x) => (x === "info" ? "home" : x));
  const hidden = now(t.hidden).filter((x) => x !== "home");
  if (!Array.isArray(tiles)) return clean({ home: usual.home, tabs: now(t.order), gone: hidden });
  // The event line, the timer and the tools used to be fixed parts, so they come along as tiles.
  const ids = [...tiles, "next", "timer", "note", "grab", "awake"];
  return clean({ home: ids.map((id) => ({ id })), tabs: now(t.order), gone: hidden });
}

/** Tiles that came with an update are added once, so they are seen. Removed ones do not come back. */
export const added: TileId[][] = [["macs", "windows", "yard"], ["yard"]]; // yard twice: it became Shipyard itself, not a link to it
export const withNew = (s: Setup, had: number): Setup => added.slice(had).flat().reduce(addTile, s);

export const addTile = (s: Setup, id: TileId): Setup => (s.home.some((x) => x.id === id) ? s : { ...s, home: [...s.home, item(id)] });
export const removeTile = (s: Setup, id: TileId): Setup => ({ ...s, home: s.home.filter((x) => x.id !== id) });
/** Any size from 1 by 1 to 4 by 4. What is asked for beyond that stops at the edge. */
const within = (n: number) => Math.max(1, Math.min(4, Math.round(n) || 1)) as Span;
export const resizeTile = (s: Setup, id: TileId, w: number, h: number): Setup => ({ ...s, home: s.home.map((x) => (x.id === id ? { ...x, w: within(w), h: within(h) } : x)) });
/** The sizes a click goes through, for those who would rather not drag. */
const steps: [Span, Span][] = [[1, 1], [2, 1], [4, 1], [2, 2], [4, 2]];
export const nextSize = (x: Item): [Span, Span] => steps[(steps.findIndex(([w, h]) => w === x.w && h === x.h) + 1) % steps.length];
const moved = <T,>(list: T[], from: number, to: number) => {
  const at = Math.max(0, Math.min(to, list.length - 1));
  if (from < 0 || from === at) return list;
  const l = [...list];
  l.splice(at, 0, ...l.splice(from, 1));
  return l;
};
export const placeTile = (s: Setup, id: TileId, to: number): Setup => ({ ...s, home: moved(s.home, s.home.findIndex((x) => x.id === id), to) });
export const addTab = (s: Setup, t: Tab): Setup => (s.tabs.includes(t) ? s : { ...s, tabs: [...s.tabs, t], gone: s.gone.filter((x) => x !== t) });
/** Home stays: without it there would be nowhere to add things back from. */
export const removeTab = (s: Setup, t: Tab): Setup => (t === "home" || !s.tabs.includes(t) ? s : { ...s, tabs: s.tabs.filter((x) => x !== t), gone: [...s.gone, t] });
export const placeTab = (s: Setup, t: Tab, to: number): Setup => ({ ...s, tabs: moved(s.tabs, s.tabs.indexOf(t), to) });
export const same = (a: Setup, b: Setup) => JSON.stringify(a) === JSON.stringify(b);

/** Names that links and older versions use for a tab, and where they lead now. */
export function whereIs(name: string): { tab: Tab; dev?: "agency" } | null {
  if (name === "agency") return { tab: "dev", dev: "agency" };
  if (name === "info" || name === "more") return { tab: "home" };
  return allTabs.includes(name as Tab) ? { tab: name as Tab } : null;
}

export type Now = { waiting: boolean; call: boolean; music: boolean };
/** Which tab the panel should open on, given what is happening. Tabs that were removed are left out. */
export function openOn(s: Setup, now: Now): Tab {
  const pick: Tab = now.waiting ? "dev" : now.call ? "home" : now.music ? "music" : "home";
  return s.tabs.includes(pick) ? pick : "home";
}
