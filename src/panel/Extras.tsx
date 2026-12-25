/** Questions from Claude Code, the clipboard and notes, the mirror, and what stands beside the closed notch. */
import { useCallback, useEffect, useRef, useState } from "react";
import { call, confirmThen, mmss, Pill, useGrow, useWhile, type Grow } from "../App";
import { field, Glyph, native, Round } from "./kit";

// ---------------------------------------------------------------- Claude Code's questions

type Question = { question: string; header?: string; options: { label: string; description?: string }[]; multiSelect?: boolean };
export type Card = { id: number; kind: "permission" | "question" | "plan"; tool: string; folder: string; path: string; detail: string; note: string; old: string | null; new: string | null; always: string | null; questions: Question[] | null; extra?: [string, string][] };

export const sampleCards: Card[] = [
  { id: 1, kind: "permission", tool: "Bash", folder: "sample", path: "~/Developer/sample", detail: "npm run build && npm test -- --run", note: "Build the app and run its tests", extra: [["run_in_background", "true"]], old: null, new: null, always: "Bash(npm run build:*) in this project, for you", questions: null },
  { id: 2, kind: "question", tool: "AskUserQuestion", folder: "sample", path: "~/Developer/sample", detail: "", note: "", old: null, new: null, always: null, questions: [{ question: "Which layout should the pricing page use?", options: [{ label: "Three columns", description: "Plans side by side" }, { label: "One table", description: "Every feature in rows" }, { label: "A short list" }] }] },
  { id: 3, kind: "permission", tool: "Edit", folder: "sample", path: "~/Developer/sample", detail: "/sample/src/index.html", note: "", old: "<h1>Hello</h1>", new: "<h1>Welcome</h1>\n<p>Good to see you.</p>", always: null, questions: null },
  { id: 4, kind: "plan", tool: "ExitPlanMode", folder: "sample", path: "~/Developer/sample", detail: "1. Measure the start.\n2. Fix the slowest step.\n3. Measure again.", note: "", old: null, new: null, always: null, questions: null },
];

export function AnswerCard({ card, open, grow, more, onLater }: { card: Card; open: boolean; grow: Grow; more: number; onLater: () => void }) {
  // The panel grows until the whole question can be read.
  const box = useRef<HTMLDivElement>(null);
  useGrow(box, open, card.id, grow);
  const [picked, setPicked] = useState<Record<string, string[]>>({});
  const [own, setOwn] = useState<Record<string, string>>({});
  const [error, setError] = useState("");
  // A click that was meant for whatever was here before must not answer the question.
  const [ready, setReady] = useState(false);
  useEffect(() => { setReady(false); if (!open) return; const id = setTimeout(() => setReady(true), 600); return () => clearTimeout(id); }, [open]);
  // Allow waits until the end was on screen, so a long command cannot hide its last line.
  const [seen, setSeen] = useState(card.kind === "question");
  const look = useCallback(() => { const el = box.current; if (el && el.clientHeight > 20 && el.scrollTop + el.clientHeight >= el.scrollHeight - 4) setSeen(true); }, []);
  useEffect(() => {
    if (!open || !box.current) return;
    const watch = new ResizeObserver(look);
    watch.observe(box.current);
    return () => watch.disconnect();
  }, [open, look]);
  const send = (choice: string) => {
    if (!ready || (!seen && choice !== "deny")) return;
    const answers = Object.fromEntries((card.questions ?? []).map((q) => [q.question, own[q.question]?.trim() || (picked[q.question] ?? []).join(", ")]));
    call("answer_card", { id: card.id, choice, answers: card.kind === "question" ? answers : null, message: null }).catch((e) => setError(String(e)));
  };
  const pick = (q: Question, label: string) => {
    setOwn((o) => ({ ...o, [q.question]: "" }));
    setPicked((p) => { const now = p[q.question] ?? []; return { ...p, [q.question]: q.multiSelect ? (now.includes(label) ? now.filter((x) => x !== label) : [...now, label]) : [label] }; });
  };
  const done = card.kind !== "question" || (card.questions ?? []).every((q) => own[q.question]?.trim() || picked[q.question]?.length);
  const lines = (text: string, sign: string, tone: string) => text.split("\n").map((l, i) => <div key={sign + i} className={`px-2 whitespace-pre-wrap ${tone}`}><span aria-hidden="true">{sign} </span>{l}</div>);
  return (
    <section aria-label="Claude is asking" className="flex min-h-0 flex-1 flex-col gap-2 px-1">
      <div className="flex items-baseline justify-between gap-2">
        <h2 className="text-[13px] font-semibold break-words">{card.kind === "question" ? "Claude has a question" : card.kind === "plan" ? "Claude has a plan" : `Claude wants to use ${card.tool}`}</h2>
        <span className="min-w-0 truncate font-mono text-[11px] text-neutral-300" translate="no">{card.path}{more > 0 && ` · ${more} more`}</span>
      </div>
      <div ref={box} onScroll={look} tabIndex={0} role="group" aria-label="What Claude asks" className="min-h-0 flex-1 overflow-y-auto overscroll-contain rounded-[12px] bg-black/30 outline-none select-text focus-visible:ring-2 focus-visible:ring-white/70">
        <div className="p-2">
        {card.questions?.map((q) => (
          <fieldset key={q.question} className="mb-2 flex flex-col gap-1 last:mb-0">
            <legend className="mb-1 px-1 text-[12px] font-medium">{q.question}</legend>
            {q.options.map((o) => {
              const on = !own[q.question] && !!picked[q.question]?.includes(o.label);
              return (
                <button key={o.label} type="button" aria-pressed={on} onClick={() => pick(q, o.label)} className={`rounded-[10px] px-2.5 py-1 text-left text-[12px] ring-1 outline-none ring-inset focus-visible:ring-2 focus-visible:ring-white/70 ${on ? "bg-white text-black ring-white [text-shadow:none]" : "bg-white/[0.07] ring-white/[0.12] hover:bg-white/[0.14]"}`}>
                  {o.label}{o.description && <span className={`block text-[11px] ${on ? "text-neutral-700" : "text-neutral-300"}`}>{o.description}</span>}
                </button>
              );
            })}
            <input type="text" name={`own-${q.question}`} aria-label={`Your own answer to: ${q.question}`} placeholder="Or type your own answer…" autoComplete="off" value={own[q.question] ?? ""} onChange={(e) => setOwn({ ...own, [q.question]: e.target.value })} className={`h-7 rounded-[10px] px-2.5 text-[12px] ${field}`} />
          </fieldset>
        ))}
        {card.kind === "plan" && <p className="px-1 text-[12px] leading-[1.45] whitespace-pre-wrap">{card.detail}</p>}
        {card.kind === "permission" && (
          <div className="font-mono text-[11px] leading-[1.5] break-all">
            <p className="px-2 whitespace-pre-wrap">{card.detail}</p>
            {card.note && <p className="px-2 pt-1 font-sans break-normal text-neutral-300">{card.note}</p>}
            {(card.old != null || card.new != null) && <div className="mt-1.5">{card.old && lines(card.old, "−", "bg-white/[0.04] text-neutral-400 line-through")}{card.new && lines(card.new, "+", "bg-white/[0.12]")}</div>}
          </div>
        )}
        {!!card.extra?.length && <dl className="mt-1.5 px-2 font-mono text-[11px] break-all">{card.extra.map(([k, v]) => <div key={k}><dt className="inline text-neutral-300">{k}: </dt><dd className="inline font-semibold whitespace-pre-wrap">{v}</dd></div>)}</dl>}
        {card.always && <p className="mt-1.5 px-2 text-[11px] break-words text-neutral-300">Always means: {card.always}</p>}
        </div>
      </div>
      {error ? <p role="alert" className="px-1 text-[11px]">{error}</p> : !seen && <p className="px-1 text-[11px] text-neutral-300">Scroll to the end to allow it.</p>}
      <div className="flex items-center gap-2" inert={!ready} style={{ opacity: ready ? 1 : 0.5 }}>
        <span className="mr-auto"><Pill wide onClick={onLater}>Later</Pill></span>
        <Pill wide onClick={() => send("deny")}>{card.kind === "plan" ? "Keep planning" : card.kind === "question" ? "Skip" : "Deny"}</Pill>
        {card.always && seen && <Pill wide onClick={() => send("always")}>Always</Pill>}
        <button type="button" disabled={!done || !seen} onClick={() => send("allow")} className="h-7 rounded-full bg-white px-4 text-[12px] font-semibold text-black outline-none [text-shadow:none] focus-visible:ring-2 focus-visible:ring-white/70 disabled:opacity-40">{card.kind === "plan" ? "Approve" : card.kind === "question" ? "Answer" : "Allow"}</button>
      </div>
    </section>
  );
}

// ---------------------------------------------------------------- Clipboard and notes

type Clip = { id: number; kind: "text" | "link" | "color" | "image" | "files"; preview: string; chars: number; pinned: boolean; thumb: string; files: string[] };
/** Typing one of these in the search shows that kind. */
const kindWords: Record<Clip["kind"], string> = { text: "text", link: "links urls", color: "colors", image: "images pictures", files: "files" };
const sampleClips = ([["text", "npm run tauri build"], ["link", "https://example.com/some/page"], ["color", "#8E8E93"], ["text", "The quick brown fox jumps over the lazy dog, twice, to make this line long enough to cut off."], ["files", "report.pdf, notes.txt"]] as const).map(([kind, preview], i) => ({ id: i + 1, kind, preview, chars: preview.length, pinned: i === 0, thumb: "", files: [] })) as Clip[];

export function ClipTab({ open, grow, onNotice }: { open: boolean; grow: Grow; onNotice: (s: string) => void }) {
  const [notes, setNotes] = useState(false);
  // Room for the row of kinds and a few more lines.
  useEffect(() => { if (!open) return; grow(100, "clip"); return () => grow(0, "clip"); }, [open, grow]);
  const [clips, setClips] = useState<Clip[]>([]);
  const [q, setQ] = useState("");
  const [copied, setCopied] = useState(false);
  const load = useCallback(() => native<Clip[]>("clip.list", {}, sampleClips).then(setClips), []);
  useWhile(open && !notes, 2000, load);
  const act = (name: string, id: number) => native(name, { id }).then(load, (e) => onNotice(String(e)));
  const find = q.trim().toLowerCase();
  const shown = clips.filter((c) => c.preview.toLowerCase().includes(find) || kindWords[c.kind].split(" ").some((w) => find.length > 2 && w.startsWith(find)));
  return (
    <div className="flex min-h-0 flex-1 flex-col gap-2 px-1">
      <div className="flex items-center gap-2">
        {notes ? <><span className="mr-auto px-1 text-[12px] text-neutral-300">Notes, saved as you type</span><Pill onClick={() => setNotes(false)}>Back</Pill></> : (
          <>
            <input type="search" name="clip-search" aria-label="Search clipboard history" placeholder="Search, or type link, color, image…" autoComplete="off" spellCheck={false} value={q} onChange={(e) => setQ(e.target.value)} className={`h-7 min-w-0 flex-1 rounded-full px-3.5 text-[12px] ${field}`} />
            <span className="sr-only" aria-live="polite">{copied ? "Copied" : ""}</span>
            <Pill onClick={() => setNotes(true)}>Notes</Pill>
            <Pill label="Clear everything that is not pinned" onClick={() => confirmThen("clip-clear", onNotice, "Press Clear again to remove everything that is not pinned", () => native("clip.clear").then(load))}>{copied ? "Copied" : "Clear"}</Pill>
          </>
        )}
      </div>
      {notes ? <Notes /> : (
        <>
          <ul className="flex min-h-0 flex-1 flex-col gap-1 overflow-y-auto overscroll-contain">
            {shown.length === 0 && <li className="px-1 text-xs text-neutral-400">{clips.length ? "Nothing matches." : "What you copy shows up here. Passwords from password managers are skipped."}</li>}
            {shown.map((c) => (
              <li key={c.id} className="group flex items-center gap-1 rounded-[10px] bg-white/[0.06] pr-1 focus-within:bg-white/[0.12] hover:bg-white/[0.12]">
                <button type="button" title="Copy again" onClick={() => native("clip.copy", { id: c.id }).then(() => { setCopied(true); setTimeout(() => setCopied(false), 1200); load(); }, (e) => onNotice(String(e)))} className="flex min-h-7 min-w-0 flex-1 items-center gap-2 rounded-[10px] px-2.5 py-1 text-left font-mono text-[12px] text-neutral-100 outline-none focus-visible:ring-2 focus-visible:ring-white/70">
                  {c.kind === "color" && <span aria-hidden="true" className="size-4 shrink-0 rounded-full ring-1 ring-white/40" style={{ background: c.preview }} />}
                  {c.thumb && <img src={c.thumb} alt="" className="h-9 max-w-20 shrink-0 rounded object-cover" />}
                  <span className="truncate">{c.preview}</span>
                </button>
                <span className={c.pinned ? "" : "opacity-0 group-focus-within:opacity-100 group-hover:opacity-100"}><Round label={c.pinned ? "Unpin" : "Pin to the top"} on={c.pinned} onClick={() => act("clip.pin", c.id)}><Glyph name="pin" size={13} /></Round></span>
                <span className="opacity-60 group-focus-within:opacity-100 group-hover:opacity-100"><Round label="Remove" onClick={() => act("clip.remove", c.id)}>×</Round></span>
              </li>
            ))}
          </ul>
        </>
      )}
    </div>
  );
}

function Notes() {
  const [text, setText] = useState<string | null>(null);
  const [state, setState] = useState("");
  const wait = useRef(0);
  const last = useRef<string | null>(null);
  const save = useCallback(() => { clearTimeout(wait.current); const t = last.current; if (t == null) return; last.current = null; call("notes_write", { text: t }).then(() => setState("Saved"), (e) => { last.current ??= t; setState(String(e)); }); }, []);
  useEffect(() => { call<string>("notes_read", undefined, "Sample note.").then(setText); return save; }, [save]);
  return (
    <>
      <textarea name="notes" aria-label="Notes" placeholder="Type anything. It is saved as you go." disabled={text == null} value={text ?? ""} onChange={(e) => { setText(e.target.value); last.current = e.target.value; setState(""); clearTimeout(wait.current); wait.current = window.setTimeout(save, 500); }} onBlur={save} className={`min-h-0 flex-1 resize-none rounded-[14px] px-3 py-2 text-[13px] leading-[1.45] ${field}`} />
      <p className="h-3.5 px-1 text-[11px] text-neutral-300" aria-live="polite">{state}</p>
    </>
  );
}

// ---------------------------------------------------------------- Mirror

export function Mirror({ onDone }: { onDone: () => void }) {
  const video = useRef<HTMLVideoElement>(null);
  const [error, setError] = useState("");
  useEffect(() => {
    let stream: MediaStream | null = null, gone = false;
    const ask = navigator.mediaDevices?.getUserMedia({ video: { width: 1280 }, audio: false }) ?? Promise.reject();
    ask.then((s) => { if (gone) return s.getTracks().forEach((t) => t.stop()); stream = s; if (video.current) video.current.srcObject = s; }, () => setError("The camera could not be opened. Allow Island under Privacy & Security, Camera."));
    // The camera goes off the moment the mirror closes.
    return () => { gone = true; stream?.getTracks().forEach((t) => t.stop()); };
  }, []);
  return (
    <div className="island-body flex flex-col gap-2">
      <div className="flex min-h-0 flex-1 items-center justify-center overflow-hidden rounded-[18px] bg-black/50">
        {error ? <p role="alert" className="px-8 text-center text-[12px] text-neutral-200">{error}</p> : <video ref={video} autoPlay playsInline muted className="size-full -scale-x-100 object-cover" />}
      </div>
      <div className="flex justify-center gap-2"><Pill wide onClick={() => native("camera.effects")}>Effects</Pill><Pill wide onClick={() => call("join_event").then(onDone, () => setError("Your next event has no meeting link."))}>Join next meeting</Pill><Pill wide onClick={onDone}>Done</Pill></div>
    </div>
  );
}

// ---------------------------------------------------------------- Beside the closed notch

export const side = { timer: 1, call: 2, awake: 4, agent: 8, face: 16 };
export type Call = { bundle: string; name: string; icon: string };

/** A small face. Its eyes follow the pointer; it naps when nothing moves and shows how Claude is doing. */
export function Face({ look, mood }: { look: [number, number]; mood: "calm" | "waiting" | "thinking" }) {
  const [asleep, setAsleep] = useState(false);
  useEffect(() => { setAsleep(false); const id = setTimeout(() => setAsleep(true), 120000); return () => clearTimeout(id); }, [look, mood]);
  const near = Math.hypot(look[0], look[1]) < 150;
  const far = Math.max(1, Math.hypot(look[0], look[1]));
  const x = mood === "thinking" ? 1.2 : (look[0] / far) * 2.2, y = mood === "thinking" ? -1.8 : Math.min(1.8, (look[1] / far) * 2);
  const r = mood === "waiting" ? 2.9 : 2;
  const nap = asleep && mood === "calm";
  return (
    <svg className="face" width="30" height="22" viewBox="0 0 30 22" fill="none" stroke="#fff" strokeWidth="1.6" strokeLinecap="round">
      {nap ? <path d="M7 10h5M18 10h5" /> : <g className="face-eyes" fill="#fff" stroke="none" style={{ transform: `translate(${x}px, ${y}px)` }}><ellipse cx="9.5" cy="9" rx={r} ry={r + 0.6} /><ellipse cx="20.5" cy="9" rx={r} ry={r + 0.6} /></g>}
      {mood === "waiting" ? <circle cx="15" cy="16.5" r="1.8" /> : <path d={near && !nap ? "M10.5 14.5q4.5 5 9 0" : "M12.5 16q2.5 1.4 5 0"} />}
    </svg>
  );
}

export function Sides({ bits, music, hidden, wing, notch, height, attention, call: now }: { bits: number; music: boolean; hidden: boolean; wing: number; notch: number; height: number; attention: boolean; call: Call | null; }) {
  const [left, setLeft] = useState<number | null>(null);
  const [secs, setSecs] = useState(0);
  const [look, setLook] = useState<[number, number]>([0, 300]);
  const has = (b: number) => (bits & b) !== 0;
  useWhile(has(side.timer) && !hidden, 1000, () => call<number | null>("timer_remaining", undefined, 754).then(setLeft));
  useWhile(has(side.call) && !hidden, 1000, () => native<{ secs?: number }>("mic.state", {}, { secs: 312 }).then((m) => setSecs(m.secs ?? 0)));
  useEffect(() => {
    if (!has(side.face) || !("__TAURI_INTERNALS__" in window)) return;
    const off = import("@tauri-apps/api/event").then((m) => m.listen<[number, number]>("island-pointer", (e) => setLook(e.payload)));
    return () => { off.then((f) => f()); };
  }, [bits]);
  const onLeft = has(side.timer) && left != null ? mmss(left) : has(side.call) ? <span className="flex items-center gap-1.5">{now?.icon && <img src={now.icon} alt="" width={16} height={16} />}{mmss(secs)}</span> : has(side.face) ? <Face look={look} mood={attention ? "waiting" : has(side.agent) ? "thinking" : "calm"} /> : null;
  // The face already shows what Claude is doing, so the ring would say it twice.
  const ring = has(side.agent) && (!has(side.face) || has(side.timer) || has(side.call)) && (music || has(side.timer) || has(side.call) || has(side.awake));
  const onRight = music || ring || has(side.awake);
  return (
    <>
      {/* The notch grows sideways, only where there is something to show. */}
      <span className="wings" data-show={!hidden && (!!onLeft || onRight)} style={{ width: notch + (onLeft ? wing : 0) + (onRight ? wing : 0), left: `calc(50% - ${notch / 2 + (onLeft ? wing : 0)}px)`, height }} aria-hidden="true" />
      <span className="wing" data-show={!hidden && !!onLeft} style={{ width: wing, left: `calc(50% - ${notch / 2 + wing}px)`, height }}>{onLeft}</span>
      <span className="wing" data-show={!hidden && onRight} style={{ width: wing, left: `calc(50% + ${notch / 2}px)`, height, gap: 7 }} aria-hidden="true">
        {music && <span className="bars"><i /><i /><i /><i /></span>}
        {ring && <span className="agent-ring" />}
        {has(side.awake) && <Glyph name="cup" size={14} />}
      </span>
    </>
  );
}
