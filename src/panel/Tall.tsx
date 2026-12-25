/** What a tile shows once it is two rows or taller: more of the same thing, not the same thing with space around it. */
import { useState, type ReactNode } from "react";
import { call, mmss, Pill, useWhile, type NextEvent } from "../App";
import type { Span } from "./layout";
import type { Mac, Yard } from "./Links";

/** Rows of 56 px with 8 px between them. */
export const tallPx = (h: number) => h * 64 - 8;
/** How many lines of a list fit under the heading and `used` more pixels. */
export const linesIn = (h: number, used = 0) => Math.max(1, Math.floor((tallPx(h) - 44 - used) / 22));

export function Big({ label, value, small, w, end, children }: { label: string; value?: string; small?: ReactNode; w: Span; end?: ReactNode; children?: ReactNode }) {
  return (
    <span className="flex h-full min-w-0 flex-col gap-1 px-3 py-2.5 text-left">
      <span className="flex min-h-4 shrink-0 items-center justify-between gap-2"><span className="truncate text-[11px] font-semibold text-neutral-300">{label}</span>{end}</span>
      {value && <span className={`shrink-0 truncate font-semibold tabular-nums ${w > 1 ? "text-[30px] leading-8" : value.length > 5 ? "text-[16px] leading-6" : "text-[24px] leading-7"}`}>{value}</span>}
      {small && <span className="line-clamp-2 shrink-0 text-[11px] leading-4 text-neutral-300">{small}</span>}
      {children}
    </span>
  );
}

export function Lines({ rows, empty }: { rows: { key: string; left?: ReactNode; text: string; right?: string }[]; empty: string }) {
  if (!rows.length) return <span className="text-[12px] text-neutral-300">{empty}</span>;
  return (
    <span className="flex min-h-0 flex-1 flex-col overflow-hidden">
      {rows.map((r) => <span key={r.key} className="flex h-[22px] shrink-0 items-center gap-2 text-[12px]">{r.left}<span className="min-w-0 flex-1 truncate" title={r.text}>{r.text}</span>{r.right && <span className="shrink-0 text-[11px] text-neutral-300 tabular-nums">{r.right}</span>}</span>)}
    </span>
  );
}

/** The last readings, kept while Island runs. They are only measured while the panel is open. */
type Reading = { cpu: number; mem: number; down: number };
const seen: Reading[] = [];
export function Graph({ stats, of, full }: { stats: Reading | null; of: keyof Reading; full?: number }) {
  if (stats && seen.at(-1) !== stats) { seen.push(stats); if (seen.length > 60) seen.shift(); }
  const top = full ?? Math.max(1e5, ...seen.map((s) => s[of]));
  const pts = seen.map((s, i) => `${100 - (seen.length - 1 - i) * (100 / 59)},${39 - Math.min(1, s[of] / top) * 37}`);
  return (
    <svg className="mt-1 min-h-0 w-full flex-1" viewBox="0 0 100 40" preserveAspectRatio="none" aria-hidden="true">
      <path d="M0 39.500H100" stroke="#fff" strokeOpacity=".18" vectorEffect="non-scaling-stroke" />
      {pts.length > 1 && <><polygon points={`${pts[0].split(",")[0]},40 ${pts.join(" ")} 100,40`} fill="#fff" fillOpacity=".13" /><polyline points={pts.join(" ")} fill="none" stroke="#fff" strokeWidth="1.5" strokeLinejoin="round" vectorEffect="non-scaling-stroke" /></>}
    </svg>
  );
}

export function Bars({ rows }: { rows: { name: string; level: number }[] }) {
  return (
    <span className="flex min-h-0 flex-1 flex-col gap-1.5 overflow-hidden pt-0.5">
      {rows.map((r) => (
        <span key={r.name} className="flex shrink-0 flex-col gap-1" title={`${r.name} ${r.level}%`}>
          <span className="flex justify-between gap-1.5 text-[11px] leading-4"><span className="truncate">{r.name}</span><span className="tabular-nums">{Math.round(r.level)}%</span></span>
          <span className="h-1 overflow-hidden rounded-full bg-white/20"><span className="block h-full origin-left rounded-full bg-white" style={{ transform: `scaleX(${Math.min(100, r.level) / 100})` }} /></span>
        </span>
      ))}
    </span>
  );
}

const time = new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" });
const day = new Intl.DateTimeFormat(undefined, { weekday: "short" });
type DayEvent = { title: string; start: number; end: number; all_day: boolean };
export function NextList({ event, open, w, h }: { event: NextEvent | null; open: boolean; w: Span; h: Span }) {
  const [list, setList] = useState<DayEvent[] | null>(null);
  const now = Date.now() / 1000;
  useWhile(open, 30000, () => call<DayEvent[]>("day_events", undefined, [
    { title: "Sample planning call", start: now + 2400, end: now + 4200, all_day: false },
    { title: "Sample dinner", start: now + 20000, end: now + 24000, all_day: false },
    { title: "Sample holiday", start: now + 86400, end: now + 170000, all_day: true },
  ]).then((l) => setList(Array.isArray(l) ? l : []), () => setList([])));
  const today = new Date().toDateString();
  const when = (e: DayEvent) => { const d = new Date(e.start * 1000); return e.start <= now && !e.all_day ? "now" : e.all_day || d.toDateString() !== today ? day.format(d) : time.format(d); };
  const rows = (list ?? []).filter((e) => e.end > now).slice(0, linesIn(h)).map((e, i) => ({ key: `${i}${e.title}`, text: e.title, right: w > 1 ? when(e) : undefined }));
  return <Big label="Next" w={w}><Lines rows={rows} empty={event?.access === "denied" ? "No calendar access" : list ? "Nothing planned" : "…"} /></Big>;
}

export function TimerBig({ left, w, h, start, cancel }: { left: number | null; w: Span; h: Span; start: (min: number, label: string) => void; cancel: () => void }) {
  if (left != null) return <Big label="Timer" value={left >= 3600 ? `${Math.floor(left / 3600)}:${mmss(left % 3600).padStart(5, "0")}` : mmss(left)} w={w}><span className="mt-auto"><Pill label="Cancel the timer" onClick={cancel}>Cancel</Pill></span></Big>;
  const all = [[25, "Focus"], [5, "Break"], [15, "Long break"], [45, "Deep work"]] as const;
  return (
    <Big label="Timer" w={w}>
      <span className="flex min-h-0 flex-1 flex-wrap content-start gap-1.5 overflow-hidden pt-0.5">
        {all.slice(0, w > 1 || h > 2 ? 4 : 2).map(([m, l]) => <Pill key={l} label={`${l}, ${m} minutes`} onClick={() => start(m, l)}>{w > 1 ? `${l} ${m}` : `${m} min`}</Pill>)}
      </span>
    </Big>
  );
}

const order = { waiting: 0, busy: 1 } as Record<string, number>;
export function MacsBig({ macs, line, w, h }: { macs: Mac[] | null; line: [string, string]; w: Span; h: Span }) {
  const all = (macs ?? []).flatMap((m) => m.sessions.map((s) => ({ ...s, mac: m.name }))).sort((a, b) => (order[a.status] ?? 2) - (order[b.status] ?? 2));
  const dot = (s: string) => <span aria-hidden="true" className={`size-2 shrink-0 rounded-full ${s === "busy" ? "status-busy bg-white" : s === "waiting" ? "ring-[1.5px] ring-white ring-inset" : "bg-white/35"}`} />;
  if (!all.length) return <Big label="Other Macs" value={line[0]} small={line[1]} w={w} />;
  return <Big label={w > 1 ? `Other Macs: ${line[0]}` : "Other Macs"} w={w}><Lines empty="" rows={all.slice(0, linesIn(h)).map((s) => ({ key: s.mac + s.id, left: dot(s.status), text: s.name || s.folder || "Session", right: w > 2 ? s.mac : undefined }))} /></Big>;
}

export function YardBig({ yard, line, w, h }: { yard: Yard | null; line: [string, string]; w: Span; h: Span }) {
  const offers = yard?.offers ?? [];
  if (!offers.length || w === 1) return <Big label="Shipyard" value={line[0]} small={line[1]} w={w} />;
  return <Big label={`Shipyard: ${line.join(" ")}`} w={w}><Lines empty="" rows={offers.slice(0, linesIn(h)).map((o) => ({ key: o[0], text: o[1] }))} /></Big>;
}
