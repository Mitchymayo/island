/**
 * Agency, a tab in the panel: write one prompt, hand it to 1 to 8 Claude Code sessions, and
 * watch every session as a small worker. Nothing is sent until Launch is pressed.
 */
import { useCallback, useEffect, useRef, useState } from "react";
import { GlassButton } from "@/components/liquid-glass";
import { Switch } from "@/components/liquid-glass/controls/Switch";
import { call, Pill, Seg, useGrow, useWhile, type Switches } from "../App";
import { PixelWorker, type State } from "./Worker";
import "./agency.css";

type Mode = "research" | "work";
type Worker = { id: string; pid: number; name: string; folder: string; state: State; waiting_for: string };
type Project = { name: string; path: string };
type Check = { blocked: string | null; uncommitted: number };
type Launched = { started: number; reports: string | null; error: string | null };

const sample = {
  projects: [{ name: "island-rs", path: "/sample/island-rs" }, { name: "another-project", path: "/sample/another" }] as Project[],
  check: { blocked: null, uncommitted: 3 } as Check,
  rewritten: "Goal: make the app open in under half a second.\n\n1. Measure how long it takes to open now, 5 runs.\n2. Find the slowest three steps.\n3. Fix them one at a time and measure after each.",
  // "?few" in the address gives four sessions, "?none" gives none.
  workers: (["working", "waiting", "working", "done", "failed", "stopped", "resting", "working"] as State[])
    .map((state, i) => ({ id: i === 6 ? "" : `a8d9c2b${i}`, pid: 100 + i, name: i === 6 ? "Fix the login form" : `Make the app faster · ${i + 1}`, folder: i === 6 ? "another-project" : "island-rs", state, waiting_for: state === "waiting" ? "permission prompt" : "" }))
    .slice(0, new URLSearchParams(location.search).has("none") ? 0 : new URLSearchParams(location.search).has("few") ? 4 : 8) as Worker[],
};

const words: Record<State, string> = { working: "Working", waiting: "Needs you", done: "Done", failed: "Failed", stopped: "Stopped", resting: "Idle" };
const live = (s: State) => s === "working" || s === "waiting";
const saved = (key: string) => localStorage.getItem(`agency.${key}`) ?? "";
const field = "bg-white/[0.08] text-white ring-1 ring-white/[0.14] outline-none ring-inset placeholder:text-neutral-400 focus-visible:ring-2 focus-visible:ring-white/60";

/** The same session always wears the same hat; sessions numbered "· 1" to "· 8" never share one. */
function hatOf(w: Worker) {
  const n = /· (\d)$/.exec(w.name);
  if (n) return Number(n[1]) - 1;
  return [...(w.id || String(w.pid))].reduce((sum, c) => sum + c.charCodeAt(0), 0);
}

export function AgencyTab({ open, grow }: { open: boolean; grow: (px: number) => void }) {
  const box = useRef<HTMLDivElement>(null);
  const [workers, setWorkers] = useState<Worker[] | null>(null);
  const [prompt, setPrompt] = useState(() => saved("prompt"));
  const [rewritten, setRewritten] = useState<{ text: string; mode: Mode } | null>(null);
  const [show, setShow] = useState<"mine" | "new">("mine");
  const [mode, setMode] = useState<Mode>(() => (saved("mode") as Mode) || "research");
  const [count, setCount] = useState(() => Number(saved("count")) || 4);
  const [projects, setProjects] = useState<Project[]>([]);
  const [dir, setDir] = useState(() => saved("dir") || localStorage.getItem("island.dir") || "");
  const [check, setCheck] = useState<Check | null>(null);
  const [doing, setDoing] = useState<"" | "rewrite" | "launch">("");
  const [note, setNote] = useState("");
  const [untrusted, setUntrusted] = useState(false);
  const [last, setLast] = useState("");
  const [dock, setDock] = useState(false);
  const [clearing, setClearing] = useState(false);

  const reading = useRef(false);
  const refresh = useCallback(async () => {
    if (reading.current) return;
    reading.current = true;
    try { setWorkers(await call<Worker[]>("agency_workers", undefined, sample.workers)); }
    catch (e) { setNote(String(e)); }
    reading.current = false;
  }, []);
  // Only while this tab is showing: every 3 seconds with a session at work, otherwise every 15.
  const active = workers?.some((w) => live(w.state)) ?? true;
  useWhile(open, active ? 3000 : 15_000, refresh);

  useEffect(() => {
    if (!open) return;
    call<Project[]>("projects", undefined, sample.projects).then((list) => {
      const root = list[0]?.path.replace(/\/[^/]+$/, "");
      const all = root ? [...list, { name: "All of Developer", path: root }] : list;
      setProjects(all);
      setDir((d) => (all.some((p) => p.path === d) ? d : (all[0]?.path ?? "")));
    }, (e) => setNote(String(e)));
  }, [open]);
  useEffect(() => {
    if (open) call<Pick<Switches, "boardwalk">>("switches", undefined, { boardwalk: dock }).then((s) => setDock(s.boardwalk), (e) => setNote(String(e)));
  }, [open]);
  const flipDock = (on: boolean) => {
    setDock(on);
    call("set_switch", { name: "boardwalk", on }, null).catch((e) => { setDock(!on); setNote(String(e)); });
  };
  useEffect(() => localStorage.setItem("agency.prompt", prompt), [prompt]);
  useEffect(() => localStorage.setItem("agency.mode", mode), [mode]);
  useEffect(() => localStorage.setItem("agency.count", String(count)), [count]);
  useEffect(() => {
    setUntrusted(false);
    if (dir) localStorage.setItem("agency.dir", dir);
  }, [dir]);
  useEffect(() => {
    setCheck(null);
    if (!open || !dir || mode !== "work") return;
    let current = true;
    call<Check>("agency_check", { dir }, sample.check).then((c) => { if (current) setCheck(c); }, (e) => { if (current) setNote(String(e)); });
    return () => { current = false; };
  }, [open, dir, mode]);

  // What is on screen is what gets sent.
  const sending = show === "new" && rewritten ? rewritten.text : prompt;
  const blank = sending.includes("[FILL IN");
  const ready = !doing && !!sending.trim() && !blank && !!dir && !(mode === "work" && (!check || check.blocked));

  const pickMode = (m: Mode) => {
    setMode(m);
    if (rewritten && rewritten.mode !== m) setShow("mine");
  };

  const rewrite = async () => {
    setDoing("rewrite");
    setNote("");
    try {
      setRewritten({ text: await call<string>("agency_rewrite", { prompt, mode, dir }, sample.rewritten), mode });
      setShow("new");
    } catch (e) { setNote(String(e)); }
    setDoing("");
  };

  const launch = async () => {
    setDoing("launch");
    setNote("");
    setUntrusted(false);
    try {
      const r = await call<Launched>("agency_launch", { prompt: sending, count, mode, dir }, { started: count, reports: null, error: null });
      const where = r.reports ? ` Reports: ${r.reports.replace(/^\/Users\/[^/]+/, "~")}` : "";
      setNote(r.error ? `${r.started} of ${count} started, then it stopped: ${r.error}${where}` : `${r.started} started.${where}`);
      // Emptied so a second press cannot start the same job twice by accident.
      setLast(sending);
      setPrompt("");
      setRewritten(null);
      setShow("mine");
      await refresh();
    } catch (e) {
      if (String(e) === "untrusted") setUntrusted(true);
      else setNote(String(e));
    }
    setDoing("");
  };

  // Claude keeps a stopped session on its list until it is cleared. The conversation stays.
  const stopped = workers?.filter((w) => w.state === "stopped" && w.id) ?? [];
  const clearStopped = async () => {
    if (clearing) return;
    setClearing(true);
    setNote("");
    const refused: string[] = [];
    // One at a time, and one that Claude refuses does not hold up the rest.
    for (const w of stopped) await call("agency_clear", { id: w.id }, null).catch((e) => refused.push(String(e)));
    await refresh();
    if (refused.length) setNote(`${refused.length} of ${stopped.length} could not be cleared: ${refused[0]}`);
    setClearing(false);
  };

  const hint = doing === "rewrite" ? "Rewriting, about 20 seconds. You can close the panel."
    : note ? note
    : blank ? "It left a blank for you. Fill in or delete the part that starts with [FILL IN."
    : mode === "work" && check?.blocked ? check.blocked
    : mode === "work" && check?.uncommitted ? `${check.uncommitted} changed ${check.uncommitted === 1 ? "file is" : "files are"} not committed. The copies won't have those changes.`
    : mode === "work" ? "Each session works in its own copy of the project."
    : "Each session writes its own report file.";

  useGrow(box, open, [workers?.length, show, rewritten?.mode, untrusted, hint].join(), grow);
  if (!open) return null;

  return (
    <div ref={box} className="min-h-0 flex-1 overflow-y-auto overscroll-contain">
      <div className="flex flex-col gap-2 px-1 pb-1">
        {workers === null && <p className="px-1 text-xs text-neutral-400">Loading…</p>}
        {workers?.length === 0 && <p className="px-1 text-xs text-neutral-400">No sessions yet. Write a prompt and press Launch.</p>}
        {!!workers?.length && <ul className="bays">{workers.map((w) => <Bay key={w.id || w.pid} worker={w} onChange={refresh} onError={setNote} />)}</ul>}

        <div className="flex items-center justify-between">
          <Seg label="Kind of job" value={mode} onChange={pickMode} options={[{ value: "research", label: "Research" }, { value: "work", label: "Work" }]} />
          <div className="flex items-center gap-2">
            {!!stopped.length && <Pill onClick={() => void clearStopped()}>{clearing ? "Clearing…" : `Clear stopped (${stopped.length})`}</Pill>}
            {rewritten
              ? <Seg label="Which prompt to send" value={show} onChange={setShow} options={[{ value: "mine", label: "Mine" }, { value: "new", label: "Rewritten" }]} />
              : last && !prompt && <Pill onClick={() => setPrompt(last)}>Use the last prompt</Pill>}
          </div>
        </div>

        <textarea
          name="prompt"
          aria-label={show === "new" ? "Rewritten prompt" : "Prompt"}
          placeholder="One prompt for every session…"
          value={sending}
          onChange={(e) => (show === "new" && rewritten ? setRewritten({ ...rewritten, text: e.target.value }) : setPrompt(e.target.value))}
          className={`w-full shrink-0 resize-none rounded-[14px] px-3.5 py-2 text-[12px] leading-[1.45] select-text ${show === "new" ? "h-[168px]" : "h-[62px]"} ${field}`}
        />

        <div className="flex items-center gap-2">
          <select aria-label="Folder" value={dir} onChange={(e) => setDir(e.target.value)} className={`h-7 min-w-0 flex-1 appearance-none truncate rounded-full px-3 text-[12px] ${field}`}>
            {projects.map((p) => <option key={p.path} value={p.path}>{p.name}</option>)}
          </select>
          <div role="group" aria-label="Number of sessions" className="flex h-7 shrink-0 items-center rounded-full bg-white/[0.08] ring-1 ring-white/[0.14] ring-inset">
            <button type="button" aria-label="One session fewer" disabled={count <= 1} onClick={() => setCount(count - 1)} className="step">−</button>
            <span className="w-4 text-center text-[12px] font-semibold tabular-nums" aria-live="polite">{count}</span>
            <button type="button" aria-label="One session more" disabled={count >= 8} onClick={() => setCount(count + 1)} className="step">+</button>
          </div>
          <GlassButton size="sm" disabled={!prompt.trim() || !!doing} onClick={rewrite}>{doing === "rewrite" ? "Rewriting…" : "Rewrite"}</GlassButton>
          <button type="button" disabled={!ready} onClick={launch} className="h-7 shrink-0 rounded-full bg-white px-3.5 text-[12px] font-semibold text-black outline-none transition-colors [text-shadow:none] hover:bg-neutral-200 focus-visible:ring-2 focus-visible:ring-white/70 focus-visible:ring-offset-2 focus-visible:ring-offset-black disabled:opacity-40">
            {doing === "launch" ? "Starting…" : `Launch ${count}`}
          </button>
        </div>

        {untrusted ? (
          <div className="flex items-center gap-2 px-1 text-[11px] text-neutral-200" role="alert">
            <p className="flex-1">Claude has not been opened in this folder before. Open it once, say yes to trusting it, then press Launch.</p>
            <Pill onClick={() => void call("launch_claude", { dir }).catch((e) => setNote(String(e)))}>Open Claude</Pill>
          </div>
        ) : <p className="min-h-4 px-1 text-[11px] break-words text-neutral-200 select-text" aria-live="polite">{hint}</p>}
        <div className="relative overflow-clip px-1 py-0.5"><Switch size="sm" theme="dark" color="#8e8e93" checked={dock} label="Boardwalk: show sessions on the Dock" onChange={flipDock} /></div>
      </div>
    </div>
  );
}

function Bay({ worker: w, onChange, onError }: { worker: Worker; onChange: () => Promise<void>; onError: (text: string) => void }) {
  const [sure, setSure] = useState(false);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    if (!sure) return;
    const id = setTimeout(() => setSure(false), 4000);
    return () => clearTimeout(id);
  }, [sure]);

  const run = (cmd: string, args: Record<string, unknown>) => {
    onError("");
    setBusy(true);
    void call(cmd, args).then(onChange, (e) => onError(String(e))).finally(() => setBusy(false));
  };
  const name = w.name || w.folder || "Session";
  const detail = w.state === "waiting" && w.waiting_for ? w.waiting_for : w.folder;
  const number = / · \d$/.exec(name)?.[0] ?? "";
  const stop = live(w.state);

  return (
    <li className="bay" data-state={w.state}>
      <button type="button" className="bay-open" title={`${name}\n${words[w.state]}, ${detail}\nClick to open it in Terminal`} aria-label={`Open ${name}, ${words[w.state]}, ${detail}`} onClick={() => (w.id ? run("agency_open", { id: w.id }) : run("focus_session", { pid: w.pid }))}>
        <span className="stage"><PixelWorker state={w.state} hat={hatOf(w)} scale={2.5} /></span>
        <span className="bay-name"><span>{number ? name.slice(0, -number.length) : name}</span>{number}</span>
        <b>{words[w.state]}</b>
      </button>
      {w.id && (
        <button type="button" className="bay-end" data-sure={sure} disabled={busy} title={stop ? "Stop this session" : "Clear it from the list"} aria-label={stop ? (sure ? `Press again to stop ${name}` : `Stop ${name}`) : `Clear ${name}`}
          onClick={() => { if (!stop) run("agency_clear", { id: w.id }); else if (sure) { setSure(false); run("agency_stop", { id: w.id }); } else setSure(true); }}>
          {sure ? "Stop?" : "×"}
        </button>
      )}
    </li>
  );
}
