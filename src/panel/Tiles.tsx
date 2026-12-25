/** Home: the tiles, and changing them in place. Drag to move, drag a corner to size, − to remove, + to add, Undo to go back. */
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { call, focusStill, mmss, Pill, useWhile, type NextEvent } from "../App";
import { field } from "./kit";
import { catalog, nextSize, type Item, type Span, type Tab, type TileId } from "./layout";
import { macsLine, SnapBig, SnapTile, type Mac, type Yard, yardLine } from "./Links";
import { PlayerTile } from "./Player";
import { Bars, Big, Graph, linesIn, MacsBig, NextList, TimerBig, YardBig } from "./Tall";

type Stats = { cpu: number; mem: number; down: number; up: number; disk_free_gb: number; battery_pct: number | null; battery_state: string };
type Usage = { five_hour: number | null; seven_day: number | null };
type City = { name: string; lat: number; lon: number };
type Weather = { now: number; high: number; low: number; sky: string };

/** Tiles fill the gaps that bigger ones leave, so the order on screen can differ a little from the list. */
const gridClass = "relative grid grid-flow-dense auto-rows-[56px] grid-cols-4 gap-2";
const place = ({ w, h }: Item) => ({ gridColumn: `span ${w}`, gridRow: `span ${h}` });
const box = "h-full w-full overflow-hidden rounded-[14px] bg-white/[0.07] text-left ring-1 ring-white/[0.14] ring-inset";
const press = "outline-none transition-colors hover:bg-white/[0.13] focus-visible:ring-2 focus-visible:ring-white/70";
function Plain({ label, value, small }: { label: string; value: string; small?: ReactNode; w?: Span }) {
  return (
    <span className="flex h-full min-w-0 flex-col justify-center px-3">
      <span className="truncate text-[11px] font-semibold text-neutral-300">{label}</span>
      <span className="flex items-baseline gap-1.5 text-[19px] leading-6 font-semibold tabular-nums">{value && <span className="shrink-0">{value}</span>}{small && <span className="truncate text-[11px] font-normal text-neutral-300">{small}</span>}</span>
    </span>
  );
}

export type HomeActs = { detail: (t: "cpu" | "mem" | "disk" | "macs" | "yard") => void; notice: (s: string) => void; day: () => void; drawer: (d: Drawer) => void; tool: (t: TileId) => void; edit: (t: TileId) => void; start: (min: number, label: string) => void; cancel: () => void };
export type Drawer = null | "timer" | "note" | "city" | "windows";

export type TileData = { macs: Mac[] | null; yard: Yard | null; open: boolean; stats: Stats | null; event: NextEvent | null; left: number | null; awake: boolean; acts: HomeActs };
/** One tile at its size. Home and its editor both use it, so what you size is what you get. */
export function TileView({ item: { id, w, h }, open, stats, event, left, awake, macs, yard, acts }: TileData & { item: Item }) {
  const button = (title: string, onClick: () => void, body: ReactNode, on?: boolean) => (
    <button type="button" title={title} aria-pressed={on} onClick={onClick} className={`${box} ${press}`}>{body}</button>
  );
  const tall = h > 1;
  if (tall) {
    const pct = (v?: number) => (v == null ? "…" : `${Math.round(v)}%`);
    switch (id) {
    case "cpu": return button("Show the busiest apps", () => acts.detail("cpu"), <Big label="CPU" value={pct(stats?.cpu)} w={w}><Graph stats={stats} of="cpu" full={100} /></Big>);
    case "mem": return button("Show what is using memory", () => acts.detail("mem"), <Big label="Memory" value={pct(stats?.mem)} w={w}><Graph stats={stats} of="mem" full={100} /></Big>);
    case "disk": return button("Show what is using storage", () => acts.detail("disk"), <Big label="Storage" value={stats ? `${Math.round(stats.disk_free_gb)}G` : "…"} small="free" w={w} />);
    case "net": return <div className={box}><Big label="Network" value={stats ? rate(stats.down) : "…"} small={stats && `up ${rate(stats.up)}`} w={w}><Graph stats={stats} of="down" /></Big></div>;
    case "next": if (event?.access !== "ask") return button("Show today and tomorrow", acts.day, <NextList event={event} open={open} w={w} h={h} />); break;
    case "timer": return <div className={box}><TimerBig left={left} w={w} h={h} start={acts.start} cancel={acts.cancel} /></div>;
    case "macs": return button("Show Claude on your other Macs", () => acts.detail("macs"), <MacsBig macs={macs} line={macsLine(macs, w === 1)} w={w} h={h} />);
    case "yard": return button("Show downloads to sort", () => acts.detail("yard"), <YardBig yard={yard} line={yardLine(yard)} w={w} h={h} />);
    case "windows": return <div className={box}><SnapBig w={w} h={h} onMore={() => acts.drawer("windows")} onNotice={acts.notice} /></div>;
    case "awake": return button("Keep the Mac awake", () => acts.tool("awake"), <Big label="Keep Awake" value={awake ? "On" : "Off"} w={w} />, awake);
    }
  }
  switch (id) {
    case "cpu": return button("Show the busiest apps", () => acts.detail("cpu"), <Plain label="CPU" value={stats ? `${Math.round(stats.cpu)}%` : "…"} />);
    case "mem": return button("Show what is using memory", () => acts.detail("mem"), <Plain label="Memory" value={stats ? `${Math.round(stats.mem)}%` : "…"} />);
    case "disk": return button("Show what is using storage", () => acts.detail("disk"), <Plain label="Storage" value={stats ? `${Math.round(stats.disk_free_gb)}G` : "…"} small={w > 1 && "free"} />);
    case "net": return <div className={box}><Plain label="Network" value={stats ? rate(stats.down) : "…"} small={stats && `up ${rate(stats.up)}`} /></div>;
    case "battery": return <div className={box}><Batteries open={open} stats={stats} w={w} h={h} /></div>;
    case "usage": return <div className={box}><Limits open={open} w={w} h={h} /></div>;
    case "weather": return button("Choose the city", () => acts.drawer("city"), <Sky open={open} w={w} h={h} />);
    case "world": return button("Choose the place", () => acts.drawer("city"), <World open={open} w={w} h={h} />);
    case "clock": return <div className={box}><Clock open={open} w={w} h={h} /></div>;
    case "music": return <div className={box}><PlayerTile open={open} small={w === 1} h={h} /></div>;
    case "next": return <NextTile event={event} small={w === 1} onDay={acts.day} />;
    case "timer": return button(left == null ? "Start a timer" : "Timer running", () => acts.drawer("timer"), <Plain label="Timer" value={left == null ? "Start" : left >= 3600 ? `${Math.floor(left / 3600)}:${mmss(left % 3600).padStart(5, "0")}` : mmss(left)} />);
    case "macs": { const [value, small] = macsLine(macs, w === 1); return button("Show Claude on your other Macs", () => acts.detail("macs"), <Plain label={catalog.macs.name} value={value} small={w > 1 && small} />); }
    case "yard": return button("Show downloads to sort", () => acts.detail("yard"), <Plain label={catalog.yard.name} value={yardLine(yard)[0]} small={yardLine(yard)[1]} />);
    case "windows": return w === 1
      ? button("Move the window you were using", () => acts.drawer("windows"), <span className="flex h-full flex-col justify-center px-3"><span className="text-[12px] leading-5 font-semibold">Windows</span><span className="truncate text-[11px] text-neutral-300">move, resize</span></span>)
      : <div className={box}><SnapTile onMore={() => acts.drawer("windows")} onNotice={acts.notice} /></div>;
    case "awake": return button("Keep the Mac awake", () => acts.tool("awake"), <Plain label="Keep Awake" value={awake ? "On" : "Off"} />, awake);
    default: return button(catalog[id].name, () => (id === "note" ? acts.drawer("note") : acts.tool(id)), (
      <span className="flex h-full min-w-0 flex-col justify-center px-3"><span className="truncate text-[12px] leading-5 font-semibold">{catalog[id].name}</span><span className="truncate text-[11px] text-neutral-300">{(catalog[id] as { tool?: string }).tool}</span></span>
    ));
  }
}

export function Tiles({ items, ...data }: TileData & { items: Item[] }) {
  return (
    <div className={gridClass}>
      {items.map((x) => <div key={x.id} style={place(x)} className="min-w-0" onContextMenu={(e) => { e.preventDefault(); data.acts.edit(x.id); }}><TileView item={x} {...data} /></div>)}
    </div>
  );
}
const rate = (b: number) => (b >= 1e6 ? `${(b / 1e6).toFixed(1)}M` : `${Math.round(b / 1e3)}K`);

export type EditActs = { select: (s: string | null) => void; move: (by: number) => void; place: (id: TileId, to: number, first: boolean) => void; size: (id: TileId, w: number, h: number, first: boolean) => void; remove: (key: string) => void; addTile: (id: TileId) => void; addTab: (t: Tab) => void; undo: () => void; reset: () => void; done: () => void };

/** The white − in the corner of a tile or a tab. */
export function Minus({ name, onClick }: { name: string; onClick: () => void }) {
  return <button type="button" tabIndex={-1} aria-label={`Remove ${name}`} title={`Remove ${name}`} onPointerDown={(e) => e.stopPropagation()} onClick={onClick} className="absolute -top-1.5 -left-1.5 z-10 flex size-5 items-center justify-center rounded-full bg-white text-[15px] leading-none font-bold text-black outline-none [text-shadow:none] hover:bg-neutral-300 focus-visible:ring-2 focus-visible:ring-white/70">−</button>;
}

/** Tiles slide to where they now belong, from wherever they are at that moment. */
function useSlide(grid: React.RefObject<HTMLElement | null>) {
  const was = useRef(new Map<string, [number, number]>());
  useLayoutEffect(() => {
    const now = new Map<string, [number, number]>();
    const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
    for (const el of Array.from(grid.current?.children ?? []) as HTMLElement[]) {
      const id = el.dataset.id!, at: [number, number] = [el.offsetLeft, el.offsetTop], from = was.current.get(id);
      now.set(id, at);
      if (!from || still || (from[0] === at[0] && from[1] === at[1])) continue;
      const m = new DOMMatrix(getComputedStyle(el).transform);
      el.animate([{ transform: `translate(${from[0] - at[0] + m.e}px, ${from[1] - at[1] + m.f}px)` }, { transform: "none" }], { duration: 260, easing: "cubic-bezier(0.22, 1, 0.36, 1)" });
    }
    was.current = now;
  });
}

export function EditHome({ view, items, gone, sel, said, canUndo, canReset, acts }: { view: (x: Item) => ReactNode; items: Item[]; gone: { value: Tab; label: string }[]; sel: string | null; said: string; canUndo: boolean; canReset: boolean; acts: EditActs }) {
  const [held, setHeld] = useState<TileId | null>(null);
  const grid = useRef<HTMLUListElement>(null);
  const passed = useRef<string | null>(null);
  const began = useRef(false);
  const over = (e: React.PointerEvent) => {
    if (!held || !grid.current) return;
    // Where tiles belong, not where they are while they slide.
    const g = grid.current.getBoundingClientRect(), x = e.clientX - g.left, y = e.clientY - g.top;
    const i = (Array.from(grid.current.children) as HTMLElement[]).findIndex((c) => x >= c.offsetLeft && x <= c.offsetLeft + c.offsetWidth && y >= c.offsetTop && y <= c.offsetTop + c.offsetHeight);
    const under = items[i]?.id ?? null;
    // Tiles of different widths slide under a still pointer. Each one is passed once until the pointer leaves it.
    if (!under || under === held) { passed.current = null; return; }
    if (under === passed.current) return;
    passed.current = under;
    // A whole drag is one step for Undo.
    acts.place(held, i, !began.current);
    began.current = true;
  };
  useSlide(grid);

  // Sizing: the tile follows the pointer, its place on the grid goes in whole steps.
  const from = useRef<{ x: number; y: number; w: number; h: number; pw: number; ph: number; cell: number; fits: number; first: boolean } | null>(null);
  const [live, setLive] = useState<{ id: TileId; w: number; h: number } | null>(null);
  // Let go outside the panel, and there is a moment to come back before it closes.
  const letGo = useRef<ReturnType<typeof setTimeout>>(undefined);
  const sizeStart = (e: React.PointerEvent<HTMLElement>, x: Item) => {
    if (e.button || !grid.current) return;
    e.preventDefault(); e.stopPropagation();
    const li = e.currentTarget.closest("li")!, g = grid.current.getBoundingClientRect();
    e.currentTarget.setPointerCapture(e.pointerId);
    acts.select(`tile:${x.id}`);
    from.current = { x: e.clientX, y: e.clientY, w: x.w, h: x.h, pw: li.offsetWidth, ph: li.offsetHeight, cell: (g.width + 8) / 4, fits: 4 - x.w - Math.round(li.offsetLeft / ((g.width + 8) / 4)), first: true };
    clearTimeout(letGo.current);
    setLive({ id: x.id, w: li.offsetWidth, h: li.offsetHeight });
    call("set_pinned", { on: true });
  };
  const sizeMove = (e: React.PointerEvent, x: Item) => {
    const f = from.current;
    if (!f || !live) return;
    const dx = e.clientX - f.x, dy = e.clientY - f.y;
    // Columns that fit to the right follow the pointer. There is no room to pull past the edge, so there a short pull counts for a whole one.
    const over = dx - f.fits * f.cell, cols = over > 0 ? f.fits + over / 32 : dx / f.cell;
    const w = Math.max(1, Math.min(4, Math.round(f.w + cols))), h = Math.max(1, Math.min(4, Math.round(f.h + dy / 64)));
    const most = grid.current!.offsetWidth - (e.currentTarget.closest("li")?.offsetLeft ?? 0);
    setLive({ id: x.id, w: Math.max(f.cell - 8, Math.min(most, f.pw + cols * f.cell)), h: Math.max(56, Math.min(248, f.ph + dy)) });
    if (w !== x.w || h !== x.h) { acts.size(x.id, w, h, f.first); f.first = false; }
  };
  const sizeEnd = () => { if (!from.current) return; from.current = null; setLive(null); letGo.current = setTimeout(() => call("set_pinned", { on: false }), 2000); };
  useEffect(() => () => { if (!from.current && !letGo.current) return; clearTimeout(letGo.current); call("set_pinned", { on: false }); }, []);

  const left = (Object.keys(catalog) as TileId[]).filter((t) => !items.some((x) => x.id === t));
  const tile = items.find((x) => `tile:${x.id}` === sel);
  const add = "h-7 rounded-full bg-white/[0.06] px-2.5 text-[12px] text-neutral-100 outline-dashed outline-1 -outline-offset-1 outline-white/30 hover:bg-white/[0.16] focus-visible:outline-2 focus-visible:outline-solid focus-visible:outline-white/70";
  return (
    <div className="flex flex-col gap-2.5 px-2 pt-1.5 pb-1">
      <ul ref={grid} aria-label="Tiles on Home" className={gridClass} onPointerMove={over} onPointerUp={() => setHeld(null)} onPointerCancel={() => setHeld(null)}>
        {items.map((x, i) => {
          const { id, w, h } = x, on = sel === `tile:${id}`, now = live?.id === id ? live : null, name = catalog[id].name;
          return (
            <li key={id} data-id={id} style={place(x)} className={`tile-edit relative min-w-0 ${now ? "z-20" : ""}`} data-held={held === id} data-on={on}>
              <div className="tile-size relative" data-live={!!now} style={now ? { width: now.w, height: now.h } : { width: "100%", height: "100%" }}>
                <div inert aria-hidden="true" className={`pointer-events-none h-full rounded-[14px] ${now ? "bg-neutral-800" : ""}`}>{view(x)}</div>
                <button
                  type="button" aria-pressed={on} aria-label={`${name}, place ${i + 1} of ${items.length}, ${w} wide, ${h} tall. Arrow keys move it, Shift and arrow keys size it, Delete removes it.`}
                  onFocus={() => acts.select(`tile:${id}`)}
                  onPointerDown={(e) => { if (e.button) return; acts.select(`tile:${id}`); passed.current = null; began.current = false; grid.current?.setPointerCapture(e.pointerId); setHeld(id); }}
                  className={`absolute inset-0 cursor-grab rounded-[14px] ring-1 outline-none ring-inset ${on ? "ring-2 ring-white" : "ring-white/[0.2]"}`}
                />
                <Minus name={name} onClick={() => acts.remove(`tile:${id}`)} />
                {/* The keyboard has Shift and the arrows, and the size button below. */}
                <span aria-hidden="true" title={`Drag to size ${name}`} className="tile-corner" onPointerDown={(e) => sizeStart(e, x)} onPointerMove={(e) => sizeMove(e, x)} onPointerUp={sizeEnd} onPointerCancel={sizeEnd} onLostPointerCapture={sizeEnd}>
                  <svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="3" strokeLinecap="round"><path d="M13.500 4.500v1a8 8 0 0 1-8 8h-1" /></svg>
                </span>
              </div>
            </li>
          );
        })}
      </ul>
      {!items.length && <p className="py-2 text-center text-[12px] text-neutral-300">Home is empty. Add a tile below, or press Undo.</p>}
      <div className="flex h-7 items-center gap-1.5">
        {sel ? (
          <>
            <Pill label="Move earlier" onClick={() => acts.move(-1)}>◀</Pill>
            <Pill label="Move later" onClick={() => acts.move(1)}>▶</Pill>
            {tile && <Pill label={`Size ${tile.w} by ${tile.h}. Press for the next size.`} onClick={() => { const [w, h] = nextSize(tile); acts.size(tile.id, w, h, true); }}>{tile.w} × {tile.h}</Pill>}
            {sel !== "tab:home" && <Pill onClick={() => acts.remove(sel)}>Remove</Pill>}
          </>
        ) : <span className="min-w-0 truncate text-[11px] text-neutral-300">Drag to move, drag a corner to size.</span>}
        <span className="sr-only" aria-live="polite">{said}</span>
        <span className="ml-auto flex shrink-0 gap-1.5">
          {canUndo && <Pill label="Undo the last change" onClick={acts.undo}>Undo</Pill>}
          {canReset && <Pill label="Put Home and the tabs back as they came" onClick={acts.reset}>Reset</Pill>}
          <button type="button" onClick={acts.done} className="h-7 rounded-full bg-white px-3.5 text-[12px] font-semibold text-black outline-none [text-shadow:none] hover:bg-neutral-300 focus-visible:ring-2 focus-visible:ring-white/70 focus-visible:ring-offset-2 focus-visible:ring-offset-black/40">Done</button>
        </span>
      </div>
      {(left.length > 0 || gone.length > 0) && (
        <div className="flex flex-wrap gap-1.5">
          {gone.map((t) => <button key={t.value} type="button" aria-label={`Add the ${t.label} tab`} onClick={() => acts.addTab(t.value)} className={add}>+ {t.label} tab</button>)}
          {left.map((t) => <button key={t} type="button" aria-label={`Add ${catalog[t].name}`} onClick={() => acts.addTile(t)} className={add}>+ {catalog[t].name}</button>)}
        </div>
      )}
    </div>
  );
}

/** The city for the weather and the place for the world clock. */
export function Places({ weather, world, onDone }: { weather: boolean; world: boolean; onDone: () => void }) {
  const [note, setNote] = useState("");
  const [city, setCity] = useState(() => load<City>("island.city")?.name ?? "");
  const [zone, setZone] = useState(() => localStorage.getItem("island.zone") ?? "Europe/London");
  return (
    <form
      className="flex flex-col gap-1.5 px-1 text-[11px] text-neutral-300"
      onSubmit={(e) => { e.preventDefault(); if (!city.trim()) return; call<City>("find_city", { name: city }, { name: city, lat: 0, lon: 0 }).then((c) => { localStorage.setItem("island.city", JSON.stringify(c)); localStorage.removeItem("island.weather"); onDone(); }, (err) => setNote(String(err))); }}
    >
      <div className="flex items-center gap-2">
        {weather && <><input type="text" name="city" aria-label="City for the weather" placeholder="City for the weather…" autoComplete="off" ref={focusStill} value={city} onChange={(e) => setCity(e.target.value)} className={`h-7 min-w-0 flex-1 rounded-full px-3 text-[12px] ${field}`} /><button type="submit" className="h-7 rounded-full bg-white/[0.09] px-2.5 text-[12px] text-white ring-1 ring-white/[0.16] outline-none ring-inset hover:bg-white/[0.18] focus-visible:ring-2 focus-visible:ring-white/70">Set</button></>}
        {world && <select name="zone" aria-label="Place for the world clock" value={zone} onChange={(e) => { setZone(e.target.value); localStorage.setItem("island.zone", e.target.value); }} className={`h-7 min-w-0 flex-1 appearance-none truncate rounded-full px-3 text-[12px] ${field}`}>{Intl.supportedValuesOf("timeZone").map((z) => <option key={z} value={z}>{z.replace(/_/g, " ")}</option>)}</select>}
        <Pill onClick={onDone}>Close</Pill>
      </div>
      {note && <p role="alert">{note}</p>}
    </form>
  );
}

function NextTile({ event, small, onDay }: { event: NextEvent | null; small: boolean; onDay: () => void }) {
  const [asked, setAsked] = useState(false);
  if (event?.access === "ask") return <button type="button" onClick={() => { call("calendar_ask"); setAsked(true); }} className={`${box} ${press}`}><Plain label="Next event" value="" small={asked ? "Waiting…" : "Allow the calendar"} /></button>;
  const has = event?.title && event.start;
  const when = has ? eventTime(event.start!, new Date()) : "";
  return (
    <div className={`${box} flex items-center`}>
      <button type="button" title="Show today and tomorrow" onClick={onDay} className={`flex h-full min-w-0 flex-1 flex-col justify-center rounded-[14px] px-3 text-left ${press}`}>
        <span className="w-full truncate text-[11px] font-semibold text-neutral-300">{has && !small ? `Next, ${when}` : "Next"}</span>
        <span className="w-full truncate text-[13px] leading-5 font-semibold">{has ? (small ? when : event.title) : event?.access === "denied" ? "No calendar access" : event ? "Nothing planned" : "…"}</span>
      </button>
      {has && event.has_link && !small && <span className="pr-2"><Pill label={`Join ${event.title}`} onClick={() => call("join_event")}>Join</Pill></span>}
    </div>
  );
}
const timeFmt = new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" });
const dayFmt = new Intl.DateTimeFormat(undefined, { weekday: "short", hour: "numeric", minute: "2-digit" });
/** "now", "in 12 min", a time for later today, or a weekday and time. */
function eventTime(start: number, now: Date) {
  const mins = Math.round((start * 1000 - now.getTime()) / 60000);
  if (mins <= 0) return "now";
  if (mins < 60) return `in ${mins} min`;
  const d = new Date(start * 1000);
  return d.toDateString() === now.toDateString() ? timeFmt.format(d) : dayFmt.format(d);
}

function Clock({ open, w, h }: { open: boolean; w: Span; h: Span }) {
  const [now, setNow] = useState(() => new Date());
  useWhile(open, 1000, () => setNow(new Date()));
  const Body = h > 1 ? Big : Plain;
  return <Body w={w} label={new Intl.DateTimeFormat(undefined, { weekday: "short", month: "short", day: "numeric" }).format(now)} value={timeFmt.format(now)} />;
}

function load<T>(key: string): T | null { try { return JSON.parse(localStorage.getItem(key) ?? "null"); } catch { return null; } }

function Batteries({ open, stats, w, h }: { open: boolean; stats: Stats | null; w: Span; h: Span }) {
  const [list, setList] = useState<{ name: string; level: number }[]>([]);
  useWhile(open, 60000, () => call<typeof list>("batteries", undefined, [{ name: "Headphones", level: 71 }]).then(setList));
  if (h > 1) return <Big label="Batteries" w={w}><Bars rows={[...(stats?.battery_pct != null ? [{ name: "This Mac", level: stats.battery_pct }] : []), ...list].slice(0, Math.floor((h * 64 - 44) / 30))} /></Big>;
  const low = list.length ? list.reduce((a, b) => (b.level < a.level ? b : a)) : null;
  return <div className="h-full" title={list.map((b) => `${b.name} ${b.level}%`).join(", ")}><Plain label="Battery" value={stats?.battery_pct != null ? `${stats.battery_pct}%` : "–"} small={low && <span title={low.name}>{`+ ${low.level}%`}</span>} /></div>;
}

/** Two rings: the 5-hour limit outside, the week inside. The number is the one that runs out first. */
function Limits({ open, w, h }: { open: boolean; w: Span; h: Span }) {
  const small = w === 1;
  const [u, setU] = useState<Usage | null>(null);
  useWhile(open, 10000, () => call<Usage | null>("claude_usage", undefined, { five_hour: 42, seven_day: 17 }).then(setU));
  if (h > 1) return <Big label="Claude" w={w} small={!u && "Turn on Claude usage in Settings"}>{u && <Bars rows={[{ name: "5 hours", level: u.five_hour ?? 0 }, { name: "This week", level: u.seven_day ?? 0 }]} />}</Big>;
  const ring = (r: number, v: number | null) => { const c = 2 * Math.PI * r; return <><circle cx="20" cy="20" r={r} stroke="#fff" strokeOpacity=".18" strokeWidth="3.5" fill="none" /><circle cx="20" cy="20" r={r} stroke="#fff" strokeWidth="3.5" fill="none" strokeLinecap="round" strokeDasharray={`${(c * Math.min(100, v ?? 0)) / 100} ${c}`} transform="rotate(-90 20 20)" /></>; };
  const most = u && Math.max(u.five_hour ?? 0, u.seven_day ?? 0);
  return (
    <div className="flex h-full items-center gap-2.5 px-3" title={u ? `5 hours ${Math.round(u.five_hour ?? 0)}%, week ${Math.round(u.seven_day ?? 0)}%` : "Turn on Claude usage in Settings"}>
      {!small && <svg width="40" height="40" className="shrink-0" aria-hidden="true">{ring(17, u?.five_hour ?? null)}{ring(11, u?.seven_day ?? null)}</svg>}
      <div className="min-w-0"><p className="text-[11px] font-semibold text-neutral-300">Claude</p><p className="text-[18px] leading-6 font-semibold tabular-nums">{most == null ? "–" : `${Math.round(most)}%`}</p></div>
    </div>
  );
}

function Sky({ open, w: wide, h }: { open: boolean; w: Span; h: Span }) {
  const city = load<City>("island.city");
  const [w, setW] = useState<Weather | null>(() => load<{ at: number; w: Weather }>("island.weather")?.w ?? null);
  useWhile(open && !!city, 60000, () => {
    const kept = load<{ at: number }>("island.weather");
    if (!city || (kept && Date.now() - kept.at < 900000)) return;
    // The US, Liberia and a few others use Fahrenheit.
    const celsius = !/-(US|LR|KY|BS|BZ|PW)$/.test(navigator.language);
    call<Weather>("weather", { lat: city.lat, lon: city.lon, celsius }, { now: 68, high: 74, low: 51, sky: "Clear" }).then((x) => { setW(x); localStorage.setItem("island.weather", JSON.stringify({ at: Date.now(), w: x })); }, () => {});
  });
  if (h > 1) return <Big label={city ? city.name : "Weather"} value={city ? (w ? `${w.now}°` : "…") : ""} small={city ? w?.sky : "Set a city"} w={wide}>{city && w && <span className="mt-auto flex flex-wrap gap-x-3 text-[12px] tabular-nums">{wide > 1 ? <><span>High {w.high}°</span><span className="text-neutral-300">Low {w.low}°</span></> : <span title={`High ${w.high}°, low ${w.low}°`}>{w.high}° <span className="text-neutral-300">{w.low}°</span></span>}</span>}</Big>;
  return <Plain label={city ? city.name : "Weather"} value={city ? (w ? `${w.now}°` : "…") : ""} small={city ? w?.sky : "Set a city"} />;
}

function World({ open, w, h }: { open: boolean; w: Span; h: Span }) {
  const zone = localStorage.getItem("island.zone") ?? "Europe/London";
  const [now, setNow] = useState(() => new Date());
  useWhile(open, 1000, () => setNow(new Date()));
  const Body = h > 1 ? Big : Plain;
  return <Body w={w} label={zone.split("/").pop()!.replace(/_/g, " ")} value={new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit", timeZone: zone }).format(now)} />;
}

/** The day's events, today and tomorrow. */
type DayEvent = { title: string; start: number; end: number; all_day: boolean; place: string; link: string | null };
export function Day({ open, onBack }: { open: boolean; onBack: () => void }) {
  const [list, setList] = useState<DayEvent[] | null>(null);
  const [note, setNote] = useState("");
  const now = Date.now() / 1000;
  useWhile(open, 30000, () => call<DayEvent[]>("day_events", undefined, [
    { title: "Sample planning call", start: now + 2400, end: now + 4200, all_day: false, place: "", link: "https://meet.google.com/x" },
    { title: "Sample dinner", start: now + 20000, end: now + 24000, all_day: false, place: "Sample Street 1", link: null },
    { title: "Sample holiday", start: now + 86400, end: now + 170000, all_day: true, place: "", link: null },
  ]).then(setList));
  useEffect(() => { if (!note) return; const id = setTimeout(() => setNote(""), 4000); return () => clearTimeout(id); }, [note]);
  const time = new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" });
  const today = new Date().toDateString();
  const days = [["Today", (e: DayEvent) => new Date(e.start * 1000).toDateString() === today || e.start < now], ["Tomorrow", (e: DayEvent) => new Date(e.start * 1000).toDateString() !== today && e.start >= now]] as const;
  return (
    <div className="flex min-h-0 flex-1 flex-col gap-1.5 px-1">
      <div className="flex items-center justify-between text-[11px] text-neutral-300"><span aria-live="polite">{note || "Today and tomorrow"}</span><Pill onClick={onBack}>Back</Pill></div>
      <div className="min-h-0 flex-1 overflow-y-auto overscroll-contain">
        {days.map(([name, on]) => {
          const mine = list?.filter(on) ?? [];
          return (
            <section key={name} className="mb-1.5">
              <h2 className="px-1 text-[11px] font-semibold text-neutral-300">{name}</h2>
              {list && !mine.length && <p className="px-1 text-xs text-neutral-400">Nothing planned.</p>}
              <ul className="flex flex-col gap-1">
                {mine.map((e, i) => (
                  <li key={i} className="flex items-center gap-2.5 rounded-[12px] bg-white/[0.07] px-3 py-1 ring-1 ring-white/[0.12] ring-inset">
                    <span className="w-16 shrink-0 font-mono text-[11px] tabular-nums">{e.all_day ? "all day" : e.start <= now ? "now" : time.format(e.start * 1000)}</span>
                    <span className="min-w-0 flex-1 truncate text-[12px]" title={e.place}>{e.title}{e.place && !e.link && <span className="text-neutral-400"> · {e.place}</span>}</span>
                    {e.link && <Pill label={`Join ${e.title}`} onClick={() => call("join_link", { link: e.link }).catch((x) => setNote(String(x)))}>Join</Pill>}
                  </li>
                ))}
              </ul>
            </section>
          );
        })}
      </div>
    </div>
  );
}

/** Focus, Break and Long break, and a ruler for any length up to three hours. */
export function TimerRow({ left, start, cancel }: { left: string | null; start: (min: number, label: string) => void; cancel: () => void }) {
  const [any, setAny] = useState(false);
  const [min, setMin] = useState(45);
  return (
    <div className="flex h-7 items-center gap-2 px-1 text-[12px] text-neutral-300">
      <span className={any && !left ? "" : "mr-auto"}>Timer</span>
      {left ? <><span className="font-mono text-[13px] text-white tabular-nums">{left} left</span><Pill onClick={cancel}>Cancel</Pill></> : any ? (
        <>
          <input type="range" className="slider ruler" aria-label="Timer length in minutes" min={1} max={180} value={min} style={{ "--fill": `${((min - 1) / 179) * 100}%` } as React.CSSProperties} onChange={(e) => setMin(Number(e.target.value))} />
          <span className="w-14 shrink-0 text-right font-mono text-white tabular-nums">{min} min</span>
          <Pill onClick={() => { start(min, "Timer"); setAny(false); }}>Start</Pill>
          <Pill onClick={() => setAny(false)}>Back</Pill>
        </>
      ) : <>{([[25, "Focus"], [5, "Break"], [15, "Long break"]] as const).map(([m, l]) => <Pill key={l} label={`${l}, ${m} minutes`} onClick={() => start(m, l)}>{l} {m}</Pill>)}<Pill label="Pick another length" onClick={() => setAny(true)}>…</Pill></>}
    </div>
  );
}
