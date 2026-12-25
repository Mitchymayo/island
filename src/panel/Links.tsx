/** The tiles that work with something else: your other Macs, your windows, your downloads. */
import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { call, Pill, useGrow, useWhile, type Grow } from "../App";
import { field } from "./kit";

const inTauri = "__TAURI_INTERNALS__" in window;
const row = "flex items-center gap-2 rounded-[12px] bg-white/[0.07] px-3 ring-1 ring-white/[0.12] ring-inset";

type Session = { id: string; name: string; folder: string; status: string };
export type Mac = { name: string; state: "wait" | "ok" | "off" | "setup"; note: string; sessions: Session[] };
const sampleMacs: Mac[] = [
  { name: "studio", state: "ok", note: "", sessions: [{ id: "1", name: "Edit the launch video", folder: "video", status: "waiting" }, { id: "2", name: "Sort the photo library", folder: "photos", status: "busy" }] },
  { name: "office", state: "off", note: "office does not answer. It may be asleep or off this network.", sessions: [] },
];
const few = !inTauri && new URLSearchParams(location.search).has("none");

/** The other Macs and what is known about them. Rust asks them and says when something changed. */
export function useMacs(open: boolean) {
  const [macs, setMacs] = useState<Mac[] | null>(null);
  useEffect(() => { if (open) call<Mac[]>("macs", undefined, few ? [] : sampleMacs).then(setMacs); }, [open]);
  useEffect(() => { if (!inTauri) return; const off = listen<Mac[]>("island-macs", (e) => setMacs(e.payload)); return () => { off.then((f) => f()); }; }, []);
  return [macs, setMacs] as const;
}

const count = (macs: Mac[], status: string) => macs.reduce((n, m) => n + m.sessions.filter((s) => s.status === status).length, 0);
/** The two lines of the tile. */
export function macsLine(macs: Mac[] | null, small: boolean): [string, string] {
  if (!macs) return ["…", ""];
  if (!macs.length) return ["Set up", small ? "" : "See Claude on another Mac"];
  const waiting = count(macs, "waiting"), busy = count(macs, "busy"), up = macs.filter((m) => m.state === "ok").length;
  const one = macs.length === 1 ? macs[0].name : `${up} of ${macs.length} on`;
  if (waiting) return [small ? `${waiting} waiting` : `${waiting} ${waiting === 1 ? "needs" : "need"} you`, one];
  if (busy) return [`${busy} working`, one];
  if (macs.every((m) => m.state === "wait")) return ["…", one];
  return up ? ["All quiet", one] : [macs.some((m) => m.state === "setup") ? "Needs setup" : "No answer", one];
}

const words: Record<string, string> = { waiting: "needs you", busy: "working", idle: "idle" };
export function Macs({ open, grow, macs, setMacs, onBack }: { open: boolean; grow: Grow; macs: Mac[] | null; setMacs: (m: Mac[]) => void; onBack: () => void }) {
  const [known, setKnown] = useState<string[]>([]);
  const [name, setName] = useState("");
  const [adding, setAdding] = useState(false);
  const [note, setNote] = useState("");
  const [gone, setGone] = useState<string[] | null>(null);
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => { call<string[]>("macs_known", undefined, ["studio", "office", "den"]).then(setKnown); }, []);
  const names = macs?.map((m) => m.name) ?? [];
  const form = adding || macs?.length === 0;
  useGrow(box, open, `${JSON.stringify(macs)}${form}${known.length}${note}`, grow);
  const set = (list: string[], then?: () => void) => call<Mac[]>("macs_set", { names: list }, list.map((n) => macs?.find((m) => m.name === n) ?? { name: n, state: "wait", note: "", sessions: [] })).then((m) => { setMacs(m); setNote(""); then?.(); }, (e) => setNote(String(e)));
  const add = (n: string) => { if (n.trim()) set([...names, n.trim()], () => { setName(""); setAdding(false); setGone(null); }); };
  const go = (n: string, screen: boolean) => call("mac_open", { name: n, screen }).catch((e) => setNote(String(e)));
  const offer = known.filter((k) => !names.includes(k));
  return (
    <div className="flex min-h-0 flex-1 flex-col gap-1.5 px-1">
      <div className="flex items-center justify-between gap-2 text-[12px] text-neutral-300">
        <span className="min-w-0 truncate" aria-live="polite">{note || (gone ? "Removed. Nothing on that Mac changed." : "Claude on your other Macs")}</span>
        <span className="flex shrink-0 gap-1">
          {gone && <Pill label="Put back the Mac that was removed" onClick={() => set(gone, () => setGone(null))}>Undo</Pill>}
          {!form && <Pill label="Add a Mac" onClick={() => setAdding(true)}>Add</Pill>}
          <Pill onClick={onBack}>Back</Pill>
        </span>
      </div>
      <div ref={box} className="min-h-0 flex-1 overflow-y-auto overscroll-contain">
        <div className="flex flex-col gap-1.5 pb-0.5">
          {form && (
            <form className="flex flex-col gap-1.5" onSubmit={(e) => { e.preventDefault(); add(name); }}>
              <div className="flex items-center gap-1.5">
                <input type="text" name="mac" aria-label="The other Mac's name or address" placeholder="user@192.168.1.20 or a name…" autoComplete="off" spellCheck={false} value={name} onChange={(e) => setName(e.target.value)} className={`h-8 min-w-0 flex-1 rounded-full px-3.5 text-[12px] ${field}`} />
                <Pill wide onClick={() => add(name)}>Add</Pill>
                {adding && <Pill onClick={() => { setAdding(false); setNote(""); }}>Cancel</Pill>}
              </div>
              {offer.length > 0 && <div className="flex flex-wrap items-center gap-1.5 text-[12px] text-neutral-300"><span className="px-1">From your SSH settings:</span>{offer.map((k) => <Pill key={k} label={`Add ${k}`} onClick={() => add(k)}>+ {k}</Pill>)}</div>}
              <p className="px-1 text-[12px] leading-[1.45] text-pretty text-neutral-300">On the other Mac, turn on Remote Login in System Settings, General, Sharing. Then run <span className="font-mono text-white" translate="no">ssh-copy-id user@address</span> once in Terminal here. Nothing gets installed there.</p>
            </form>
          )}
          {macs?.map((m) => (
            <section key={m.name} aria-label={m.name} className="flex flex-col gap-1">
              <div className="group flex h-7 items-center gap-1.5 pl-1">
                <span aria-hidden="true" className={`size-2 shrink-0 rounded-full ${m.state === "ok" ? "bg-white" : "ring-1 ring-white/60 ring-inset"}`} />
                <h2 className="min-w-0 flex-1 truncate text-[13px] font-semibold" translate="no">{m.name}</h2>
                {m.state !== "setup" && <Pill label={`See the screen of ${m.name}`} onClick={() => go(m.name, true)}>Screen</Pill>}
                <Pill label={`Open Terminal on ${m.name}`} onClick={() => go(m.name, false)}>Terminal</Pill>
                <Pill label={`Remove ${m.name}`} onClick={() => { const before = names; set(names.filter((n) => n !== m.name), () => setGone(before)); }}>×</Pill>
              </div>
              {m.note && <p className="px-1 text-[12px] leading-[1.4] break-words text-neutral-200 select-text">{m.note}</p>}
              {m.state === "wait" && <p className="px-1 text-[12px] text-neutral-300">Asking…</p>}
              {m.state === "ok" && !m.sessions.length && <p className="px-1 text-[12px] text-neutral-300">No Claude sessions are running.</p>}
              {[...m.sessions].sort((a, b) => Number(b.status === "waiting") - Number(a.status === "waiting")).map((s, i) => (
                <div key={s.id || i} className={`${row} h-8 text-[12px]`}>
                  <span className="min-w-0 flex-1 truncate">{s.name || "Session"}</span>
                  {s.folder !== s.name && <span className="max-w-28 shrink-0 truncate font-mono text-[11px] text-neutral-300">{s.folder}</span>}
                  <span className={`shrink-0 ${s.status === "waiting" ? "rounded-full bg-white px-2 py-0.5 text-[11px] font-semibold text-black [text-shadow:none]" : "text-neutral-300"}`}>{words[s.status] ?? s.status}</span>
                </div>
              ))}
            </section>
          ))}
        </div>
      </div>
    </div>
  );
}

/** Places a window can go: its name for the native part, what it is called, and where it sits (x, y, width, height in twelfths). */
const places: [string, string, [number, number, number, number] | string][] = [
  ["leftHalf", "Left half", [0, 0, 6, 12]], ["rightHalf", "Right half", [6, 0, 6, 12]], ["topHalf", "Top half", [0, 0, 12, 6]], ["bottomHalf", "Bottom half", [0, 6, 12, 6]],
  ["topLeft", "Top left", [0, 0, 6, 6]], ["topRight", "Top right", [6, 0, 6, 6]], ["bottomLeft", "Bottom left", [0, 6, 6, 6]], ["bottomRight", "Bottom right", [6, 6, 6, 6]],
  ["firstThird", "First third", [0, 0, 4, 12]], ["centerThird", "Center third", [4, 0, 4, 12]], ["lastThird", "Last third", [8, 0, 4, 12]],
  ["firstTwoThirds", "First two thirds", [0, 0, 8, 12]], ["lastTwoThirds", "Last two thirds", [4, 0, 8, 12]], ["maximize", "Fill the screen", [0, 0, 12, 12]],
  ["center", "Center", [3, 3, 6, 6]], ["nextDisplay", "Next screen", "M6 12h11M12.5 7l5 5-5 5"], ["restore", "Put it back", "M8 7 4 11l4 4M4 11h9a4.500 4.500 0 0 1 0 9h-3"],
];
function Place({ at }: { at: (typeof places)[number][2] }) {
  return (
    <svg width="26" height="20" viewBox={typeof at === "string" ? "0 1 24 22" : "0 0 26 20"} aria-hidden="true" fill="none" stroke="currentColor">
      {typeof at === "string" ? <path d={at} strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" /> : (
        <><rect x="1" y="1" width="24" height="18" rx="3" strokeWidth="1.3" opacity="0.7" /><rect x={3 + (at[0] / 12) * 20} y={3 + (at[1] / 12) * 14} width={(at[2] / 12) * 20} height={(at[3] / 12) * 14} rx="1.2" fill="currentColor" stroke="none" /></>
      )}
    </svg>
  );
}
const snapButton = "flex items-center justify-center rounded-[9px] text-white outline-none transition-colors hover:bg-white/[0.2] focus-visible:ring-2 focus-visible:ring-white/70 active:bg-white/[0.3]";
const snap = (id: string, onNotice: (s: string) => void) => call("window_snap", { action: id }).then(() => onNotice(""), (e) => onNotice(String(e)));

/** Three places on the tile itself. The tile's own name opens the rest. */
export function SnapTile({ onMore, onNotice }: { onMore: () => void; onNotice: (s: string) => void }) {
  return (
    <div className="flex h-full items-center gap-0.5 pr-2">
      <button type="button" title="Show every place" onClick={onMore} className="h-full min-w-0 flex-1 truncate rounded-[14px] pl-3 text-left text-[12px] font-semibold outline-none hover:bg-white/[0.1] focus-visible:ring-2 focus-visible:ring-white/70">Windows</button>
      {["leftHalf", "rightHalf", "maximize"].map((id) => { const p = places.find((x) => x[0] === id)!; return <button key={id} type="button" aria-label={p[1]} title={p[1]} onClick={() => snap(id, onNotice)} className={`h-9 w-8 ${snapButton}`}><Place at={p[2]} /></button>; })}
    </div>
  );
}
/** As many places as the tile has room for, the most used ones first. */
const first = ["leftHalf", "rightHalf", "maximize", "restore"];
export function SnapBig({ w, h, onMore, onNotice }: { w: number; h: number; onMore: () => void; onNotice: (s: string) => void }) {
  const cols = Math.min(places.length, Math.floor((w * 102 - 20) / 40)), rows = Math.floor((h * 64 - 44) / 38);
  const all = [...first.map((id) => places.find((p) => p[0] === id)!), ...places.filter((p) => !first.includes(p[0]))];
  return (
    <div className="flex h-full flex-col px-1.5 pb-1.5">
      <button type="button" title="Show every place" onClick={onMore} className="h-8 shrink-0 truncate rounded-[10px] px-1.5 text-left text-[11px] font-semibold text-neutral-300 outline-none hover:text-white focus-visible:ring-2 focus-visible:ring-white/70">Windows</button>
      <div className="grid min-h-0 flex-1 content-start gap-0.5" style={{ gridTemplateColumns: `repeat(${cols}, minmax(0, 1fr))` }}>
        {all.slice(0, cols * rows).map(([id, name, at]) => <button key={id} type="button" aria-label={name} title={name} onClick={() => snap(id, onNotice)} className={`h-9 ${snapButton}`}><Place at={at} /></button>)}
      </div>
    </div>
  );
}
type Groups = { groups: { title: string; count: number }[]; back: boolean };
export function SnapRow({ onNotice, onClose }: { onNotice: (s: string) => void; onClose: () => void }) {
  const [g, setG] = useState<Groups>({ groups: [], back: false });
  const read = () => call<Groups>("window_groups", undefined, { groups: [{ title: "Code: Terminal, Xcode", count: 2 }, { title: "Web: Safari", count: 3 }], back: false }).then(setG, () => {});
  useEffect(() => { read(); }, []);
  const arrange = (group: number | null, title: string) => call("window_arrange", { group, title }).then(() => { onNotice(""); setTimeout(read, 400); }, (e) => onNotice(String(e)));
  return (
    <div className="flex flex-col gap-1">
      <div className="flex items-center justify-between px-1 text-[12px] text-neutral-300"><span>Move the window you were using</span><Pill onClick={onClose}>Close</Pill></div>
      <div className="grid grid-cols-9 gap-1">
        {places.map(([id, name, at]) => <button key={id} type="button" aria-label={name} title={name} onClick={() => snap(id, onNotice)} className={`h-9 bg-white/[0.07] ${snapButton}`}><Place at={at} /></button>)}
      </div>
      {/* The row keeps its height while the windows are being looked up, so nothing jumps. */}
      <div className="flex h-8 items-center gap-1.5 overflow-hidden px-1 text-[12px] text-neutral-300">
        {g.groups.length || g.back ? <span className="shrink-0">Side by side:</span> : <span>No similar windows to put side by side.</span>}
        {g.back && <Pill onClick={() => arrange(null, "")}>Put Back</Pill>}
        {g.groups.slice(0, 2).map((x, i) => <button key={x.title} type="button" title={x.title} onClick={() => arrange(i, x.title)} className="h-7 min-w-0 truncate rounded-full bg-white/[0.12] px-3 text-[12px] text-white outline-none hover:bg-white/[0.2] focus-visible:ring-2 focus-visible:ring-white/70">{x.title}</button>)}
      </div>
    </div>
  );
}

type Undo = { key: string; name: string; trashed: boolean };
/** own: Island sorts. shipyard: the Shipyard app is open and does it. off: nobody. An offer is its key, the line, the button and the full story. */
export type Yard = { mode: "own" | "shipyard" | "off"; offers?: string[][]; ready?: boolean; denied?: boolean; failed?: boolean; total?: number; others?: { key: string; name: string; keep: string }[]; undo?: Undo[] };
const sampleYard: Yard = {
  mode: "own", ready: true, total: 17, offers: [["1", "Lease agreement 2026 → Contracts", "File it", ""], ["2", "photo (1).jpg is the same as photo.jpg", "Trash it", ""], ["3", "Sample.dmg: Sample is installed", "Trash it", ""]],
  others: [{ key: "4", name: "launch video final.mp4", keep: "Movies" }, { key: "5", name: "project.zip", keep: "" }], undo: [{ key: "6", name: "2026-03-03 Sample Invoice.pdf", trashed: false }],
};
export function useYard(open: boolean) {
  const [yard, setYard] = useState<Yard | null>(null);
  const read = () => call<Yard>("yard", undefined, few ? { mode: "off" } : sampleYard).then(setYard);
  useWhile(open, 3000, read);
  return [yard, read] as const;
}
/** The two parts of the tile. */
export function yardLine(y: Yard | null): [string, string] {
  if (!y || (y.mode === "own" && !y.ready)) return ["…", ""];
  if (y.mode === "off") return ["", "Turn on"];
  if (y.denied) return ["", "Needs access"];
  const n = y.offers?.length ?? 0;
  return n || y.mode === "shipyard" ? [String(n), "to sort"] : [String(y.total ?? 0), (y.total ?? 0) === 1 ? "file" : "files"];
}
/** What to do with each download. Every move can be undone, except emptying the Trash. */
export function Downloads({ open, grow, yard, read, onBack }: { open: boolean; grow: Grow; yard: Yard | null; read: () => void; onBack?: () => void }) {
  const box = useRef<HTMLDivElement>(null);
  const [note, setNote] = useState("");
  const [undo, setUndo] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [sure, setSure] = useState(false);
  const offers = yard?.offers ?? [], others = yard?.others ?? [], past = (yard?.undo ?? []).filter((u) => u.key !== undo), own = yard?.mode === "own";
  useGrow(box, open, `${yard?.mode}${yard?.ready}${yard?.denied}${offers.length}/${others.length}/${past.length}${sure}`, grow);
  const run = (action: string, key: string) => {
    if (busy) return;
    setBusy(key);
    setUndo(null);
    call<{ text: string; undo?: string | null }>("yard_do", { action, key }, { text: "Done", undo: action === "undo" ? null : "6" }).then((a) => { setNote(a.text); setUndo(a.undo ?? null); }, (e) => setNote(String(e))).finally(() => { setBusy(null); read(); });
  };
  const turnOn = () => call("set_switch", { name: "yard", on: true }).then(() => { setTimeout(read, 600); }, (e) => setNote(String(e)));
  const takeOver = () => call("yard_takeover").then(() => turnOn(), (e) => setNote(String(e)));
  const empty = () => { setSure(false); setBusy("empty"); call("yard_empty").then(() => { setNote("The Trash is empty"); setUndo(null); }, (e) => setNote(String(e))).finally(() => { setBusy(null); read(); }); };
  const head = "px-1 pt-2 pb-0.5 text-[12px] font-medium text-neutral-300";
  const line = `${row} h-9 pr-1.5`;
  const say = "px-1 py-1 text-[12px] leading-[1.45] text-pretty text-neutral-200";
  return (
    <div className="flex min-h-0 flex-1 flex-col gap-1.5 px-1">
      <div className="flex items-center justify-between gap-2 text-[12px] text-neutral-300">
        <span className="min-w-0 truncate" aria-live="polite">{note || (offers.length ? `${offers.length} ${offers.length === 1 ? "suggestion" : "suggestions"}` : "Shipyard: your downloads")}</span>
        <span className="flex shrink-0 gap-1">{undo && <Pill label="Undo the last move" onClick={() => run("undo", undo)}>Undo</Pill>}{onBack && <Pill onClick={onBack}>Back</Pill>}</span>
      </div>
      <div ref={box} className="min-h-0 flex-1 overflow-y-auto overscroll-contain">
        <div>
          {yard?.mode === "off" && <><p className={say}>Shipyard keeps your Downloads folder in order. It can suggest a clear name and a folder for each document, and find extra copies and installers you are done with. Files are read on this Mac only. Nothing moves until you click.</p><div className="px-1 pt-1"><Pill onClick={turnOn}>Turn On</Pill></div></>}
          {own && !yard.ready && <p className={say}>Looking through Downloads…</p>}
          {yard?.denied && <p className={say}>macOS does not let Island look into Downloads. Allow it in System Settings, Privacy &amp; Security, Files &amp; Folders, then press Look Again.</p>}
          {yard?.failed && <p className={say}>The last look did not finish.</p>}
          {yard?.mode === "shipyard" && <><p className={say}>The separate Shipyard app is open, so it does the sorting{offers.length ? "" : ". It has nothing to sort right now"}. Island can do all of it, with the same undo list.</p><div className="px-1 pt-1 pb-1.5"><Pill onClick={takeOver}>Quit the App, Sort Here</Pill></div></>}
          {own && yard.ready && !yard.denied && !yard.total && <p className={say}>Downloads is empty.</p>}
          {offers.length > 0 && <ul className="flex flex-col gap-1">{offers.map(([key, text, button, story]) => (
            <li key={key} className={line}>
              <span className="min-w-0 flex-1 truncate text-[12px]" title={story || text}>{text}</span>
              {own && <Pill label={`Skip: ${text}`} onClick={() => run("skip", key)}>Skip</Pill>}
              <Pill label={`${button}: ${text}`} onClick={() => run("accept", key)}>{busy === key ? "Working…" : button}</Pill>
            </li>
          ))}</ul>}
          {others.length > 0 && <><h2 className={head}>No suggestion{(yard?.total ?? 0) - offers.length > others.length ? `, newest ${others.length} of ${(yard?.total ?? 0) - offers.length}` : ""}</h2><ul className="flex flex-col gap-1">{others.map((o) => (
            <li key={o.key} className={line}>
              <button type="button" title={`${o.name}: show in Finder`} onClick={() => run("show", o.key)} className="min-w-0 flex-1 truncate rounded text-left text-[12px] outline-none hover:underline focus-visible:ring-2 focus-visible:ring-white/70">{o.name}</button>
              {o.keep && <Pill label={`Keep ${o.name} in ${o.keep}`} onClick={() => run("keep", o.key)}>{`To ${o.keep}`}</Pill>}
              <Pill label={`Move ${o.name} to the Trash`} onClick={() => run("trash", o.key)}>Trash</Pill>
            </li>
          ))}</ul></>}
          {past.length > 0 && <><h2 className={head}>Recently sorted</h2><ul className="flex flex-col gap-1">{past.map((u) => <li key={u.key} className={line}><span className="min-w-0 flex-1 truncate text-[12px]" title={u.name}>{u.name}</span>{u.trashed && <span className="shrink-0 text-[11px] text-neutral-300">in the Trash</span>}<Pill label={`Undo: ${u.name}`} onClick={() => run("undo", u.key)}>Undo</Pill></li>)}</ul></>}
          {own && yard.ready && <div className="flex flex-wrap items-center gap-1.5 px-1 pt-2 text-[12px]">
            {sure ? <><span className="text-neutral-200">Empty the Trash for good?</span><Pill onClick={() => setSure(false)}>Cancel</Pill><Pill onClick={empty}>Delete for Good</Pill></>
              : <><Pill onClick={() => run("scan", "scan")}>Look Again</Pill><Pill onClick={() => setSure(true)}>{busy === "empty" ? "Emptying…" : "Empty Trash…"}</Pill></>}
          </div>}
        </div>
      </div>
    </div>
  );
}
