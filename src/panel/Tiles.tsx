/** The tiles on the Info tab. Edit them in place: drag to move, − to remove, + to add. */
import { useEffect, useRef, useState, type ReactNode } from "react";
import { call, Pill, useWhile } from "../App";
import { field } from "./kit";
import { PlayerTile } from "./Player";

type Stats = { cpu: number; mem: number; down: number; up: number; disk_free_gb: number; battery_pct: number | null; battery_state: string };
type Usage = { five_hour: number | null; seven_day: number | null };
type City = { name: string; lat: number; lon: number };
type Weather = { now: number; high: number; low: number; sky: string };
const names = { cpu: "CPU", mem: "Memory", disk: "Storage", net: "Network", battery: "Batteries", usage: "Claude limits", weather: "Weather", world: "World clock", music: "Music" };
export type TileName = keyof typeof names;
const wide: TileName[] = ["music"];
const usual: TileName[] = ["cpu", "mem", "disk", "music", "net", "weather"];

export function loadTiles(): TileName[] {
  try {
    const saved = JSON.parse(localStorage.getItem("island.tiles") ?? "null") as TileName[] | null;
    return saved ? saved.filter((t, i) => t in names && saved.indexOf(t) === i) : usual;
  } catch { return usual; }
}
/** How many rows of three the tiles fill. */
export const tileRows = (t: TileName[]) => {
  let rows = 0, used = 3;
  for (const x of t) { const w = wide.includes(x) ? 3 : 1; if (used + w > 3) { rows++; used = 0; } used += w; }
  return rows;
};

const box = "h-[56px] w-full rounded-[14px] bg-white/[0.07] text-left ring-1 ring-white/[0.14] ring-inset";
function Plain({ label, value, small }: { label: string; value: string; small?: ReactNode }) {
  return (
    <div className="flex h-full flex-col justify-center px-3.5">
      <p className="truncate text-[11px] font-semibold tracking-wider text-neutral-300">{label}</p>
      <p className="flex items-baseline gap-1.5 text-[21px] leading-7 font-semibold tabular-nums"><span className="shrink-0">{value}</span>{small && <span className="truncate text-[11px] font-normal text-neutral-300">{small}</span>}</p>
    </div>
  );
}

export function Tiles({ open, stats, tiles, onOpen }: { open: boolean; stats: Stats | null; tiles: TileName[]; onOpen: (t: "cpu" | "mem" | "disk") => void }) {
  const click = (t: "cpu" | "mem" | "disk", title: string, body: ReactNode) => (
    <button type="button" title={title} onClick={() => onOpen(t)} className={`${box} outline-none transition-colors hover:bg-white/[0.13] focus-visible:ring-2 focus-visible:ring-white/70`}>{body}</button>
  );
  const show = (t: TileName) => {
    switch (t) {
      case "cpu": return click("cpu", "Show the busiest apps", <Plain label="CPU ›" value={stats ? `${Math.round(stats.cpu)}%` : "…"} />);
      case "mem": return click("mem", "Show what is using memory", <Plain label="MEM ›" value={stats ? `${Math.round(stats.mem)}%` : "…"} />);
      case "disk": return click("disk", "Show what is using storage", <Plain label="SSD free ›" value={stats ? `${Math.round(stats.disk_free_gb)}G` : "…"} />);
      case "net": return <div className={box}><Plain label="NETWORK" value={stats ? rate(stats.down) : "…"} small={stats && `up ${rate(stats.up)}`} /></div>;
      case "battery": return <div className={box}><Batteries open={open} stats={stats} /></div>;
      case "usage": return <div className={box}><Limits open={open} /></div>;
      case "weather": return <div className={box}><Sky open={open} /></div>;
      case "world": return <div className={box}><World open={open} /></div>;
      case "music": return <div className={box}><PlayerTile open={open} /></div>;
    }
  };
  return <div className="grid grid-cols-3 gap-x-2.5 gap-y-2">{tiles.map((t) => <div key={t} className={wide.includes(t) ? "col-span-3" : "min-w-0"}>{show(t)}</div>)}</div>;
}
const rate = (b: number) => (b >= 1e6 ? `${(b / 1e6).toFixed(1)}M` : `${Math.round(b / 1e3)}K`);

export function EditTiles({ tiles, onChange, onDone }: { tiles: TileName[]; onChange: (t: TileName[]) => void; onDone: (keep: boolean) => void }) {
  const [held, setHeld] = useState<TileName | null>(null);
  const grid = useRef<HTMLUListElement>(null);
  const [note, setNote] = useState("");
  const place = (t: TileName, to: number) => { const l = tiles.filter((x) => x !== t); l.splice(Math.max(0, Math.min(to, l.length)), 0, t); if (l.join() !== tiles.join()) onChange(l); };
  const over = (e: React.PointerEvent) => {
    if (!held || !grid.current) return;
    const i = Array.from(grid.current.children).findIndex((c) => { const r = c.getBoundingClientRect(); return e.clientX >= r.left && e.clientX <= r.right && e.clientY >= r.top && e.clientY <= r.bottom; });
    if (i >= 0) place(held, i);
  };
  const left = (Object.keys(names) as TileName[]).filter((t) => !tiles.includes(t));
  const [city, setCity] = useState(() => load<City>("island.city")?.name ?? "");
  const [zone, setZone] = useState(() => localStorage.getItem("island.zone") ?? "Europe/London");
  return (
    <div className="flex min-h-0 flex-1 flex-col gap-2 px-1">
      <div className="flex items-center justify-between text-[11px] text-neutral-300">
        <span aria-live="polite">{note || "Drag a tile to move it. The arrow keys work too."}</span>
        <span className="flex gap-1"><Pill onClick={() => onDone(false)}>Cancel</Pill><Pill onClick={() => onDone(true)}>Done</Pill></span>
      </div>
      <ul ref={grid} className="grid grid-cols-3 gap-x-2.5 gap-y-2" onPointerMove={over} onPointerUp={() => setHeld(null)} onPointerCancel={() => setHeld(null)}>
        {tiles.map((t, i) => (
          <li key={t} className={`tile-edit relative h-11 ${wide.includes(t) ? "col-span-3" : ""}`} data-held={held === t}>
            <button
              type="button" aria-label={`${names[t]}, place ${i + 1} of ${tiles.length}`}
              onPointerDown={(e) => { grid.current?.setPointerCapture(e.pointerId); setHeld(t); }}
              onKeyDown={(e) => { const by = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -3, ArrowDown: 3 }[e.key]; if (by) { e.preventDefault(); place(t, i + by); } }}
              className="size-full cursor-grab rounded-[14px] bg-white/[0.12] text-[12px] ring-1 ring-white/[0.2] outline-none ring-inset focus-visible:ring-2 focus-visible:ring-white/70"
            >{names[t]}</button>
            <button type="button" aria-label={`Remove ${names[t]}`} onClick={() => onChange(tiles.filter((x) => x !== t))} className="absolute -top-1.5 -left-1.5 size-5 rounded-full bg-white text-[14px] leading-none font-bold text-black outline-none [text-shadow:none] focus-visible:ring-2 focus-visible:ring-white/70">−</button>
          </li>
        ))}
      </ul>
      {left.length > 0 && <div className="flex flex-wrap gap-1.5">{left.map((t) => <Pill key={t} label={`Add ${names[t]}`} onClick={() => onChange([...tiles, t])}>+ {names[t]}</Pill>)}</div>}
      {(tiles.includes("weather") || tiles.includes("world")) && (
        <form
          className="flex items-center gap-2 text-[11px] text-neutral-300"
          onSubmit={(e) => { e.preventDefault(); call<City>("find_city", { name: city }, { name: city, lat: 0, lon: 0 }).then((c) => { localStorage.setItem("island.city", JSON.stringify(c)); localStorage.removeItem("island.weather"); setCity(c.name); setNote(`Weather for ${c.name}`); }, (err) => setNote(String(err))); }}
        >
          {tiles.includes("weather") && <><input type="text" name="city" aria-label="City for the weather" placeholder="City for the weather…" autoComplete="off" value={city} onChange={(e) => setCity(e.target.value)} className={`h-7 min-w-0 flex-1 rounded-full px-3 text-[12px] ${field}`} /><button type="submit" className="h-7 rounded-full bg-white/[0.09] px-2.5 text-[12px] text-white ring-1 ring-white/[0.16] outline-none ring-inset hover:bg-white/[0.18] focus-visible:ring-2 focus-visible:ring-white/70">Set</button></>}
          {tiles.includes("world") && <select name="zone" aria-label="Place for the world clock" value={zone} onChange={(e) => { setZone(e.target.value); localStorage.setItem("island.zone", e.target.value); }} className={`h-7 min-w-0 flex-1 appearance-none truncate rounded-full px-3 text-[12px] ${field}`}>{Intl.supportedValuesOf("timeZone").map((z) => <option key={z} value={z}>{z.replace(/_/g, " ")}</option>)}</select>}
        </form>
      )}
    </div>
  );
}

function load<T>(key: string): T | null { try { return JSON.parse(localStorage.getItem(key) ?? "null"); } catch { return null; } }

function Batteries({ open, stats }: { open: boolean; stats: Stats | null }) {
  const [list, setList] = useState<{ name: string; level: number }[]>([]);
  useWhile(open, 60000, () => call<typeof list>("batteries", undefined, [{ name: "Headphones", level: 71 }]).then(setList));
  const low = list.length ? list.reduce((a, b) => (b.level < a.level ? b : a)) : null;
  return <div className="h-full" title={list.map((b) => `${b.name} ${b.level}%`).join(", ")}><Plain label="BATTERY" value={stats?.battery_pct != null ? `${stats.battery_pct}%` : "–"} small={low && <span title={low.name}>{`+ ${low.level}%`}</span>} /></div>;
}

/** Two rings: the 5-hour limit outside, the week inside. The number is the one that runs out first. */
function Limits({ open }: { open: boolean }) {
  const [u, setU] = useState<Usage | null>(null);
  useWhile(open, 10000, () => call<Usage | null>("claude_usage", undefined, { five_hour: 42, seven_day: 17 }).then(setU));
  const ring = (r: number, v: number | null) => { const c = 2 * Math.PI * r; return <><circle cx="20" cy="20" r={r} stroke="#fff" strokeOpacity=".18" strokeWidth="3.5" fill="none" /><circle cx="20" cy="20" r={r} stroke="#fff" strokeWidth="3.5" fill="none" strokeLinecap="round" strokeDasharray={`${(c * Math.min(100, v ?? 0)) / 100} ${c}`} transform="rotate(-90 20 20)" /></>; };
  const most = u && Math.max(u.five_hour ?? 0, u.seven_day ?? 0);
  return (
    <div className="flex h-full items-center gap-2.5 px-3" title={u ? `5 hours ${Math.round(u.five_hour ?? 0)}%, week ${Math.round(u.seven_day ?? 0)}%` : "Turn on Claude usage under More, Settings"}>
      <svg width="40" height="40" aria-hidden="true">{ring(17, u?.five_hour ?? null)}{ring(11, u?.seven_day ?? null)}</svg>
      <div className="min-w-0"><p className="text-[11px] font-semibold tracking-wider text-neutral-300">CLAUDE</p><p className="text-[18px] leading-6 font-semibold tabular-nums">{most == null ? "–" : `${Math.round(most)}%`}</p></div>
    </div>
  );
}

function Sky({ open }: { open: boolean }) {
  const city = load<City>("island.city");
  const [w, setW] = useState<Weather | null>(() => load<{ at: number; w: Weather }>("island.weather")?.w ?? null);
  useWhile(open && !!city, 60000, () => {
    const kept = load<{ at: number }>("island.weather");
    if (!city || (kept && Date.now() - kept.at < 900000)) return;
    // The US, Liberia and a few others use Fahrenheit.
    const celsius = !/-(US|LR|KY|BS|BZ|PW)$/.test(navigator.language);
    call<Weather>("weather", { lat: city.lat, lon: city.lon, celsius }, { now: 68, high: 74, low: 51, sky: "Clear" }).then((x) => { setW(x); localStorage.setItem("island.weather", JSON.stringify({ at: Date.now(), w: x })); }, () => {});
  });
  return <Plain label={city ? city.name.toUpperCase() : "WEATHER"} value={city ? (w ? `${w.now}°` : "…") : "–"} small={city ? w?.sky : "set a city"} />;
}

function World({ open }: { open: boolean }) {
  const zone = localStorage.getItem("island.zone") ?? "Europe/London";
  const [now, setNow] = useState(() => new Date());
  useWhile(open, 1000, () => setNow(new Date()));
  return <Plain label={zone.split("/").pop()!.replace(/_/g, " ").toUpperCase()} value={new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit", timeZone: zone }).format(now)} />;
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
