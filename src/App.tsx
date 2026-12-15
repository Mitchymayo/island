import { useCallback, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { GlassButton, GlassTabs } from "@/components/liquid-glass";
import { Switch } from "@/components/liquid-glass/controls/Switch";
import { AgencyTab } from "./agency/Agency";
import { draggable } from "./vendor/dragout.js";

type Tab = "info" | "dev" | "agency" | "clip" | "music" | "shelf" | "more";
type Side = "shelf" | "claude";
type Stats = { cpu: number; mem: number; disk_free_gb: number; battery_pct: number | null; battery_state: string };
type Layout = { notch_w: number; notch_h: number; peek_w: number; ask_w: number };
type Project = { name: string; path: string };
type Session = { pid: number; name: string; folder: string; status: string; kind: string };
type Usage = { five_hour: number | null; seven_day: number | null; five_hour_resets_at: number | null; seven_day_resets_at: number | null; age_secs: number };
type Clip = { id: number; preview: string; chars: number };
type NowPlaying = { app: string; playing: boolean; title: string; artist: string; art_url: string; position: number; duration: number };
type ShelfItem = { name: string; path: string; is_dir: boolean };
type Switches = { login: boolean; shell_ping: boolean; usage: boolean; song: boolean; mic: boolean; shipyard: boolean };
type NextEvent = { access: "ok" | "ask" | "denied"; title: string | null; start: number | null; has_link: boolean };
type TabPrefs = { order: Tab[]; hidden: Tab[] };
type Layout2 = Layout & { wing: number };
type Port = { pid: number; name: string; port: number; local_only: boolean };
type Ports = { lights: { name: string; port: number; up: boolean }[]; ports: Port[] };
type TopApp = { pid: number; name: string; cpu: number; mem_mb: number };
type Storage = { total_gb: number; free_gb: number; folders: { name: string; path: string; gb: number }[]; other_gb: number | null; done: number; todo: number };
type Memory = { used_gb: number; total_gb: number; swap_gb: number; apps: { pid: number; name: string; mem_mb: number; count: number }[] };
type Git = { branch: string; ahead: number; behind: number; changed: number; pr: string | null; run: { name: string; status: string; conclusion: string } | null };
type Output = { id: number; name: string; current: boolean };

/** The Windows version has fewer tabs so far, no notch and no glass. "?windows" shows it in a browser. */
export const onWindows = navigator.userAgent.includes("Windows") || new URLSearchParams(location.search).has("windows");
const windowsTabs: Tab[] = ["info", "agency", "clip", "shelf"];
/** Commands the Windows version does not have. They answer with nothing. */
const macOnly = ["next_event", "set_project", "tour_demo", "set_held"];
const fileManager = onWindows ? "File Explorer" : "Finder";

const tabs = ([
  { value: "info", label: "Info" },
  { value: "dev", label: "Dev" },
  { value: "agency", label: "Agency" },
  { value: "clip", label: "Clip" },
  { value: "music", label: "Music" },
  { value: "shelf", label: "Shelf" },
  { value: "more", label: "More" },
] as { value: Tab; label: string }[]).filter((t) => !onWindows || windowsTabs.includes(t.value));

const inTauri = "__TAURI_INTERNALS__" in window;

/** The first-run walkthrough. Each step shows the real tab with a caption under it. */
const tour: { tab: Tab; title: string; text: string }[] = onWindows ? [
  { tab: "info", title: "Welcome to Island", text: "Rest the pointer on the small bar at the top of the screen to open this panel. Ctrl+Alt+Space opens it from the keyboard." },
  { tab: "agency", title: "Agency", text: "Hand one prompt to up to 8 Claude sessions at once and watch each one work. The one waving needs you. Click it to open it." },
  { tab: "clip", title: "Clip", text: "The last 30 things you copied. Click one to copy it again. Passwords from password managers are skipped." },
  { tab: "shelf", title: "Shelf", text: "Drag files up to the bar and wait a moment for the panel, then drop them here. Drag them out anywhere later." },
] : [
  { tab: "info", title: "Welcome to Island", text: "Rest the pointer on the notch, or click it, to open this panel. Control-Option-Space opens it from the keyboard." },
  { tab: "info", title: "Info", text: "Your Mac at a glance, the next calendar event and a timer. Click the CPU tile to see the busiest apps and quit one." },
  { tab: "dev", title: "Dev", text: "Pick a project, then open Terminal or Claude in it. See Claude sessions, listening ports and git status below." },
  { tab: "agency", title: "Agency", text: "Hand one prompt to up to 8 Claude sessions at once and watch each one work. The one waving needs you. Click it to open it." },
  { tab: "clip", title: "Clip", text: "The last 30 things you copied. Click one to copy it again. Passwords from password managers are skipped." },
  { tab: "music", title: "Music", text: "Control Spotify or Music, and choose which speakers or headphones the sound plays on." },
  { tab: "shelf", title: "Shelf", text: "Drag files up to the notch to hold them here, then drag them out anywhere. Drop a folder on the right half to open Claude in it." },
  { tab: "more", title: "More", text: "Tools: quick note, grab text from the screen, speed test, prompter. Settings holds the switches. Tabs hides or reorders tabs." },
  { tab: "info", title: "Under the notch", text: "While closed, short lines appear under the notch: a finished timer, a waiting Claude session, an upcoming event." },
];

function loadTabPrefs(): TabPrefs {
  const all = tabs.map((t) => t.value);
  try {
    const saved = JSON.parse(localStorage.getItem("island.tabs") ?? "{}") as Partial<TabPrefs>;
    const order = (saved.order ?? []).filter((t) => all.includes(t));
    // A tab added by an update goes to its usual place, not to the end.
    all.forEach((t, i) => { if (!order.includes(t)) order.splice(Math.min(i, order.length), 0, t); });
    return { order, hidden: (saved.hidden ?? []).filter((t) => all.includes(t) && t !== "more") };
  } catch {
    return { order: all, hidden: [] };
  }
}
/** Calls the Rust side. In a plain browser it resolves with the sample value instead. */
/** The web demo: the same panel in a browser, on sample data, with a drawn notch to hover. */
const demo = !inTauri && new URLSearchParams(location.search).has("demo");

export function call<T>(cmd: string, args?: Record<string, unknown>, sample?: T): Promise<T> {
  if (onWindows && macOnly.includes(cmd)) return Promise.resolve(null as T);
  return inTauri ? invoke<T>(cmd, args) : Promise.resolve(sample as T);
}

const sample = {
  stats: { cpu: 17, mem: 49, disk_free_gb: 599, battery_pct: 88, battery_state: "plugged" } as Stats,
  projects: [{ name: "island-rs", path: "/sample/island-rs" }, { name: "another-project", path: "/sample/another" }] as Project[],
  sessions: [
    { pid: 1, name: "Fix the login form", folder: "island-rs", status: "busy", kind: "interactive" },
    { pid: 2, name: "Write the release notes", folder: "another-project", status: "waiting", kind: "background" },
  ] as Session[],
  usage: { five_hour: 42, seven_day: 17, five_hour_resets_at: null, seven_day_resets_at: null, age_secs: 20 } as Usage,
  clips: [
    { id: 0, preview: "npm run tauri build", chars: 19 },
    { id: 1, preview: "The quick brown fox jumps over the lazy dog, twice, to make this line long enough to cut off.", chars: 93 },
    { id: 2, preview: "https://example.com/some/page", chars: 29 },
  ] as Clip[],
  playing: { app: "Music", playing: true, title: "Sample Song Title", artist: "Sample Artist", art_url: "", position: 62, duration: 214 } as NowPlaying,
  shelf: [
    { name: "report.pdf", path: "/sample/report.pdf", is_dir: false },
    { name: "island-rs", path: "/sample/island-rs", is_dir: true },
    { name: "a-very-long-file-name-that-needs-cutting.png", path: "/sample/long.png", is_dir: false },
  ] as ShelfItem[],
  switches: { login: false, shell_ping: true, usage: true, song: false, mic: true, shipyard: true } as Switches,
  event: { access: "ok", title: "Sample planning call", start: Date.now() / 1000 + 2400, has_link: true } as NextEvent,
  ports: {
    lights: [{ name: "Local model", port: 8080, up: true }, { name: "Search", port: 8888, up: false }],
    // "?many" in the address gives a long list, to check that the panel grows.
    ports: (new URLSearchParams(location.search).has("many") ? [3000, 3001, 5173, 7777, 8000, 8080, 8888, 8899, 9229, 11434, 5432, 6379] : [3000, 8080, 8000]).map((port, i) => ({ pid: 11 + i, name: ["node", "llama-server", "python3"][i % 3], port, local_only: i % 3 !== 2 })),
  } as Ports,
  apps: [{ pid: 21, name: "Sample App", cpu: 84.2, mem_mb: 1220 }, { pid: 22, name: "Browser Helper", cpu: 31.5, mem_mb: 640 }, { pid: 23, name: "node", cpu: 12.1, mem_mb: 210 }] as TopApp[],
  memory: {
    used_gb: 17.6, total_gb: 36, swap_gb: 0.4,
    apps: [["Browser Helper", 5210, 14], ["Sample App", 2840, 1], ["Code Helper", 1930, 9], ["node", 1210, 6], ["WindowServer", 880, 1], ["Music", 420, 1], ["Terminal", 310, 1]].map(([name, mem_mb, count], i) => ({ pid: 40 + i, name, mem_mb, count })),
  } as Memory,
  storage: {
    total_gb: 994, free_gb: 599, other_gb: 61, done: 48, todo: 48,
    folders: [
      { name: "~/Developer", path: "", gb: 142.3 },
      { name: "~/Movies", path: "", gb: 58.6 },
      { name: "Applications", path: "", gb: 41.2 },
      { name: "Library/Application Support", path: "", gb: 33.9 },
      { name: "~/.ollama", path: "", gb: 24.1 },
      { name: "Library/Caches", path: "", gb: 18.7 },
      { name: "~/Downloads", path: "", gb: 9.4 },
      { name: "~/Documents", path: "", gb: 5.2 },
    ],
  } as Storage,
  git: { branch: "main", ahead: 1, behind: 0, changed: 3, pr: "#12 Add the settings page", run: { name: "CI", status: "completed", conclusion: "success" } } as Git,
  outputs: [{ id: 1, name: "MacBook Pro Speakers", current: true }, { id: 2, name: "Headphones", current: false }] as Output[],
};

export default function App() {
  // In a plain browser (no Tauri) the panel stays open so the layout can be checked.
  const [open, setOpen] = useState(!inTauri && !demo);
  // Web demo only: open after a short rest on the drawn notch, close shortly after leaving.
  const demoTimer = useRef(0);
  const demoSoon = (to: boolean, ms: number) => { clearTimeout(demoTimer.current); demoTimer.current = window.setTimeout(() => setOpen(to), ms); };
  useEffect(() => {
    if (!demo) return;
    document.documentElement.classList.add("demo");
    const fit = () => { document.documentElement.style.zoom = String(Math.min(1, window.innerWidth / 460)); };
    fit();
    window.addEventListener("resize", fit);
    // A tap outside the panel closes it, since touch has no "leave".
    const away = (e: PointerEvent) => { if (!(e.target as Element).closest(".island, .demo-notch")) demoSoon(false, 0); };
    document.addEventListener("pointerdown", away);
    return () => { window.removeEventListener("resize", fit); document.removeEventListener("pointerdown", away); };
  }, []);
  const [tab, setTabRaw] = useState<Tab>(() => (tabs.some((t) => t.value === localStorage.getItem("island.tab")) ? (localStorage.getItem("island.tab") as Tab) : "info"));
  const setTab = useCallback((t: Tab) => { setTabRaw(t); localStorage.setItem("island.tab", t); }, []);
  const [tabPrefs, setTabPrefsRaw] = useState(loadTabPrefs);
  const setTabPrefs = useCallback((p: TabPrefs) => { setTabPrefsRaw(p); localStorage.setItem("island.tabs", JSON.stringify(p)); }, []);
  const shownTabs = tabPrefs.order.filter((t) => !tabPrefs.hidden.includes(t)).map((t) => tabs.find((x) => x.value === t)!);
  const [wings, setWings] = useState<[boolean, boolean]>([false, false]);
  // Extra panel height a long list asked for. The native glass grows by the same amount.
  const [extra, setExtra] = useState(0);
  const grow = useCallback((px: number) => { setExtra(px); call("set_panel_extra", { px }); }, []);
  const [wingLeft, setWingLeft] = useState<number | null>(null);
  const [prompt, setPrompt] = useState<string | null>(null);
  // The walkthrough shows once. `tourAuto` plays it by itself (the demo launch).
  const [tourStep, setTourStep] = useState<number | null>(() => (inTauri && localStorage.getItem("island.tour") !== "1" ? 0 : null));
  const [tourAuto, setTourAuto] = useState(false);
  const endTour = useCallback(() => {
    localStorage.setItem("island.tour", "1");
    setTourStep(null);
    setTourAuto((auto) => { if (auto) call("set_pinned", { on: false }); return false; });
  }, []);
  useEffect(() => {
    if (new URLSearchParams(location.search).has("tour")) setTourStep(0);
    call<boolean>("tour_demo", undefined, false).then((demo) => { if (demo) { setTourStep(0); setTourAuto(true); } });
  }, []);
  useEffect(() => {
    if (tourStep == null) return;
    setTabRaw(tour[tourStep].tab);
    if (!tourAuto || !open) return;
    const id = setTimeout(() => (tourStep + 1 < tour.length ? setTourStep(tourStep + 1) : endTour()), 6500);
    return () => clearTimeout(id);
  }, [tourStep, tourAuto, open, endTour]);
  const islandRef = useRef<HTMLDivElement>(null);
  const [stats, setStats] = useState<Stats | null>(inTauri ? null : sample.stats);
  const [layout, setLayout] = useState<Layout2>({ notch_w: 190, notch_h: 32, peek_w: 300, ask_w: 400, wing: 64 });
  const [peek, setPeek] = useState<[string, number | null] | null>(null);
  // A line with a button: id, text, button.
  const [ask, setAsk] = useState<[number, string, string] | null>(null);
  const [attention, setAttention] = useState(false);
  // A browser download in progress: shown as a thin line under the closed notch.
  const [download, setDownload] = useState<{ name: string; fraction: number; count: number } | null>(null);
  // Held open by a deep press (Force Touch) on the top of the panel.
  const [held, setHeld] = useState(false);
  const heldRef = useRef(held);
  heldRef.current = held;
  // While files are dragged over the panel: which half the pointer is on.
  const [dropSide, setDropSide] = useState<Side | null>(null);
  const [shelfVersion, setShelfVersion] = useState(0);
  const [notice, setNotice] = useState("");

  useEffect(() => {
    if (!inTauri) return;
    const dropped = async (side: Side, paths: string[]) => {
      setDropSide(null);
      if (side === "claude" && paths.length === 1 && (await invoke<boolean>("is_dir", { path: paths[0] }))) {
        if (!onWindows) setTab("dev");
        invoke("launch_claude", { dir: paths[0] }).catch((err) => setNotice(String(err)));
      } else {
        await invoke("shelf_add", { paths });
        setShelfVersion((v) => v + 1);
        setTab("shelf");
        if (side === "claude") setNotice("Claude opens in one folder at a time, so these went to the shelf.");
      }
    };
    const readLayout = () => invoke<Layout2>("layout").then(setLayout);
    readLayout();
    invoke<boolean>("is_expanded").then(setOpen);
    // The Claude shortcut works before the Dev tab has ever been opened.
    call("set_project", { dir: localStorage.getItem("island.dir") || null });
    const off = [
      listen<boolean>("island-expanded", (e) => setOpen(e.payload)),
      listen<Stats>("island-stats", (e) => setStats(e.payload)),
      listen<[string, number | null] | null>("island-peek", (e) => setPeek(e.payload)),
      listen<[number, string, string] | null>("island-ask", (e) => setAsk(e.payload)),
      listen<boolean>("island-attention", (e) => setAttention(e.payload)),
      listen<{ name: string; fraction: number; count: number } | null>("island-download", (e) => setDownload(e.payload)),
      listen<boolean>("island-held", (e) => setHeld(e.payload)),
      listen("island-layout", readLayout),
      listen<[boolean, boolean]>("island-wings", (e) => setWings(e.payload)),
      listen("island-focus", () => setTimeout(() => islandRef.current?.querySelector<HTMLElement>("button, [tabindex]")?.focus(), 80)),
      // On Windows the app catches the files itself and says where they are.
      listen<Side | null>("island-drag", (e) => setDropSide(e.payload)),
      listen<[Side, string[]]>("island-drop", (e) => void dropped(...e.payload)),
      getCurrentWebview().onDragDropEvent((e) => {
        const p = e.payload;
        if (p.type === "leave") return setDropSide(null);
        const side = p.position.x / window.devicePixelRatio > window.innerWidth / 2 ? "claude" : "shelf";
        if (p.type !== "drop") return setDropSide(side);
        void dropped(side, p.paths);
      }),
    ];
    return () => off.forEach((p) => p.then((f) => f()));
  }, []);

  useEffect(() => {
    if (!notice) return;
    const id = setTimeout(() => setNotice(""), 5000);
    return () => clearTimeout(id);
  }, [notice]);

  // The timer readout beside the closed notch.
  useWhile(wings[0] && !open, 1000, () => call<number | null>("timer_remaining", undefined, null).then(setWingLeft));

  const shownRef = useRef(shownTabs);
  shownRef.current = shownTabs;
  // A hidden tab cannot stay selected.
  useEffect(() => {
    if (!shownTabs.some((t) => t.value === tab)) setTab(shownTabs[0].value);
  }, [shownTabs, tab, setTab]);

  // Keyboard: Escape lets the panel close, Command-1 to 7 pick a tab.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        (document.activeElement as HTMLElement | null)?.blur();
        setPrompt(null);
        call("set_pinned", { on: false });
        call("set_held", { on: false });
      } else if ((onWindows ? e.ctrlKey : e.metaKey) && e.key >= "1" && e.key <= String(shownRef.current.length)) {
        e.preventDefault();
        setTab(shownRef.current[Number(e.key) - 1].value);
      }
    };
    // A text field in use keeps the panel open even if the pointer drifts away.
    const typing = (e: FocusEvent) => (e.target as HTMLElement).matches?.("input, textarea") && call("set_pinned", { on: e.type === "focusin" });
    window.addEventListener("keydown", onKey);
    window.addEventListener("focusin", typing);
    window.addEventListener("focusout", typing);
    return () => { window.removeEventListener("keydown", onKey); window.removeEventListener("focusin", typing); window.removeEventListener("focusout", typing); };
  }, [setTab]);

  // Two-finger swipe left or right moves one tab. macOS already applies the
  // natural-scrolling setting to these numbers.
  const swipe = useRef({ sum: 0, at: 0 });
  const onWheel = (e: React.WheelEvent) => {
    if (prompt != null || Math.abs(e.deltaX) < Math.abs(e.deltaY) * 1.5) return;
    const now = performance.now();
    if (now - swipe.current.at < 420) return;
    swipe.current.sum += e.deltaX;
    if (Math.abs(swipe.current.sum) < 70) return;
    const i = shownTabs.findIndex((t) => t.value === tab) + (swipe.current.sum > 0 ? 1 : -1);
    swipe.current = { sum: 0, at: now };
    if (i >= 0 && i < shownTabs.length) setTab(shownTabs[i].value);
  };

  const top = onWindows ? 12 : Math.max(layout.notch_h, 28);

  // Deep press: pressing harder on the top of the panel (the notch and the row of tabs)
  // holds the panel open, and pressing harder again lets it go. The mark under the notch
  // widens with the pressure, so the press can be felt and seen before it lands.
  const topRef = useRef(top);
  topRef.current = top;
  useEffect(() => {
    const el = islandRef.current;
    if (!el) return;
    const inZone = (e: Event) => {
      const m = e as MouseEvent;
      return m.clientY <= topRef.current + 46 && !(m.target as Element).closest("button, a, input, textarea, select, [role='tab'], [role='radio'], .tour");
    };
    const press = (v: number) => el.style.setProperty("--press", String(Math.min(1, Math.max(0, v))));
    // Stops the system's own deep-press action (Look Up) on the panel.
    const begin = (e: Event) => e.preventDefault();
    // webkitForce runs from 1 (a click) to 2 (the deep press).
    const changed = (e: Event) => { if (inZone(e)) press((e as MouseEvent & { webkitForce: number }).webkitForce - 1); };
    const deep = (e: Event) => { if (inZone(e)) call("set_held", { on: !heldRef.current }); };
    const up = () => press(0);
    el.addEventListener("webkitmouseforcewillbegin", begin);
    el.addEventListener("webkitmouseforcechanged", changed);
    el.addEventListener("webkitmouseforcedown", deep);
    window.addEventListener("mouseup", up);
    return () => {
      el.removeEventListener("webkitmouseforcewillbegin", begin);
      el.removeEventListener("webkitmouseforcechanged", changed);
      el.removeEventListener("webkitmouseforcedown", deep);
      window.removeEventListener("mouseup", up);
    };
  }, []);

  return (
    <div className="flex h-full justify-center" style={{ "--notch-h": `${top}px` } as React.CSSProperties}>
      {demo && (
        <>
          <div className="demo-glass" data-open={open} style={{ "--extra": `${extra}px` } as React.CSSProperties} aria-hidden="true" />
          <button
            type="button"
            className="demo-notch"
            aria-label="Open the panel"
            aria-expanded={open}
            onPointerEnter={(e) => e.pointerType === "mouse" && demoSoon(true, 250)}
            onPointerLeave={(e) => e.pointerType === "mouse" && !open && clearTimeout(demoTimer.current)}
            onClick={() => demoSoon(true, 0)}
          />
          <p className="demo-hint" data-show={!open}>Rest the pointer on the notch, or tap it</p>
        </>
      )}
      {onWindows && <div className="win-panel" data-show={open ? "open" : peek ? "peek" : wings[0] && wingLeft != null ? "timer" : "bar"} style={{ "--extra": `${extra}px` } as React.CSSProperties} aria-hidden="true" />}
      {/* One line under the notch while the panel is closed. */}
      <div className="peek" data-show={!open && !!peek && !ask} style={{ width: layout.peek_w - 28 }} aria-live="polite">
        <span className="min-w-0 truncate">{peek?.[0]}</span>
        {peek?.[1] != null && (
          <span className="h-1 w-24 shrink-0 overflow-hidden rounded-full bg-white/20" aria-hidden="true">
            <span className="block h-full origin-left rounded-full bg-white transition-transform duration-150" style={{ transform: `scaleX(${peek[1]})` }} />
          </span>
        )}
      </div>
      <div className="ask" data-show={!open && !!ask} inert={open || !ask} style={{ width: layout.ask_w - 24 }} aria-live="polite">
        <span className="min-w-0 flex-1 truncate" title={ask?.[1]}>{ask?.[1]}</span>
        {ask && <Pill key={ask[0]} onClick={() => invoke("answer_ask", { id: ask[0] })}>{ask[2]}</Pill>}
      </div>
      <span className="download" data-show={!!download && !open && !peek && !ask} data-known={!!download && download.fraction >= 0} style={{ width: Math.min(layout.notch_w * 0.6, 120) }} aria-hidden="true">
        <span style={{ transform: `scaleX(${download && download.fraction >= 0 ? download.fraction : 1})` }} />
      </span>
      <span className="attention" data-show={attention && !open && !peek && !ask} style={{ width: Math.min(layout.notch_w * 0.3, 56) }} aria-hidden="true" />

      <span className="wing" data-show={wings[0] && !open && !peek && !ask && wingLeft != null} style={{ width: layout.wing, left: `calc(50% - ${layout.notch_w / 2 + layout.wing}px)`, height: top }}>{wingLeft != null ? mmss(wingLeft) : ""}</span>

      <span className="wing" data-show={wings[1] && !open && !peek && !ask} style={{ width: layout.wing, left: `calc(50% + ${layout.notch_w / 2}px)`, height: top }} aria-hidden="true">
        <span className="bars"><i /><i /><i /><i /></span>
      </span>

      <div className="island" data-open={open} data-held={held} inert={!open} ref={islandRef} onWheel={onWheel} onPointerEnter={demo ? () => clearTimeout(demoTimer.current) : undefined} onPointerLeave={demo ? (e) => e.pointerType === "mouse" && demoSoon(false, 300) : undefined} style={{ "--extra": `${extra}px` } as React.CSSProperties}>
        {prompt != null ? (
          <Prompter text={prompt} onDone={() => { setPrompt(null); call("set_pinned", { on: false }); }} />
        ) : (
        <div className="island-body flex flex-col gap-3">
          <div className="flex justify-center">
            <GlassTabs key={shownTabs.map((t) => t.value).join()} aria-label="Panel" size="sm" value={tab} onValueChange={setTab} options={shownTabs} />
          </div>
          {notice && <p className="-my-1.5 truncate px-1 text-center text-[11px] text-neutral-200" aria-live="polite">{notice}</p>}

          {tab === "info" && <Info open={open} stats={stats} grow={grow} />}
          {tab === "dev" && <Dev open={open} grow={grow} />}
          {/* Kept while other tabs show, so a rewrite or launch under way is not lost. */}
          <AgencyTab open={open && tab === "agency"} grow={grow} />
          {tab === "clip" && <ClipTab open={open} />}
          {tab === "music" && <Music open={open} />}
          {tab === "shelf" && <Shelf version={shelfVersion} onNotice={setNotice} />}
          {tab === "more" && <More onPrompt={setPrompt} onTour={() => setTourStep(0)} tabPrefs={tabPrefs} setTabPrefs={setTabPrefs} />}
        </div>
        )}

        <span className="hold-mark" aria-hidden="true" />
        {held && <span className="sr-only" role="status">Panel held open</span>}

        {tourStep != null && prompt == null && (
          <div className="tour" role="dialog" aria-label="Walkthrough">
            <div className="min-w-0 flex-1">
              <p className="text-[12px] font-semibold">{tour[tourStep].title} <span className="font-normal text-neutral-400 tabular-nums">{tourStep + 1} of {tour.length}</span></p>
              <p className="text-[11px] leading-[1.35] text-neutral-200">{tour[tourStep].text}</p>
            </div>
            <div className="flex shrink-0 flex-col gap-1">
              <Pill wide onClick={() => { setTourAuto(false); tourStep + 1 < tour.length ? setTourStep(tourStep + 1) : endTour(); }}>{tourStep + 1 < tour.length ? "Next" : "Done"}</Pill>
              <Pill wide onClick={() => (tourStep > 0 ? (setTourAuto(false), setTourStep(tourStep - 1)) : endTour())}>{tourStep > 0 ? "Back" : "Skip"}</Pill>
            </div>
          </div>
        )}

        {dropSide && (
          <div className="drop-zones" aria-hidden="true">
            <div data-on={dropSide === "shelf"}>Hold on the shelf</div>
            <div data-on={dropSide === "claude"}>Open folder in Claude</div>
          </div>
        )}
      </div>
    </div>
  );
}

/** Runs `fn` now and then on a timer, only while `on` is true. */
export function useWhile(on: boolean, ms: number, fn: () => void) {
  const ref = useRef(fn);
  ref.current = fn;
  useEffect(() => {
    if (!on) return;
    ref.current();
    const id = setInterval(() => ref.current(), ms);
    return () => clearInterval(id);
  }, [on, ms]);
}

export function Pill({ children, onClick, label, wide }: { children: ReactNode; onClick: () => void; label?: string; wide?: boolean }) {
  return (
    <button
      type="button"
      aria-label={label}
      onClick={onClick}
      className={`h-7 shrink-0 rounded-full bg-white/[0.09] text-[12px] text-white ring-1 ring-white/[0.16] outline-none ring-inset transition-colors hover:bg-white/[0.18] focus-visible:ring-2 focus-visible:ring-white/70 active:bg-white/[0.26] ${wide ? "px-3.5" : "px-2.5"}`}
    >
      {children}
    </button>
  );
}

export function Seg<T extends string>({ value, onChange, options, label }: { value: T; onChange: (v: T) => void; options: { value: T; label: string }[]; label: string }) {
  return (
    <div role="tablist" aria-label={label} className="flex gap-1">
      {options.map((o) => (
        <button
          key={o.value}
          type="button"
          role="tab"
          aria-selected={value === o.value}
          onClick={() => onChange(o.value)}
          className={`h-6 rounded-full px-2.5 text-[11px] outline-none transition-colors focus-visible:ring-2 focus-visible:ring-white/70 ${value === o.value ? "bg-white/[0.22] text-white" : "text-neutral-300 hover:bg-white/[0.1]"}`}
        >
          {o.label}
        </button>
      ))}
    </div>
  );
}

/** The most the panel may grow, matching MAX_EXTRA on the Rust side. */
const MAX_EXTRA = 400;

/**
 * Grows the panel so a scrolling box fits its content without scrolling, up to MAX_EXTRA,
 * and gives the room back on leaving. `ref` is the scrolling box; its children are the content.
 */
export function useGrow(ref: React.RefObject<HTMLElement | null>, active: boolean, dep: unknown, grow: (px: number) => void) {
  const asked = useRef(0);
  useLayoutEffect(() => {
    const el = ref.current;
    const island = el?.closest<HTMLElement>(".island");
    if (!active || !el || !island) {
      if (asked.current) grow((asked.current = 0));
      return;
    }
    // Text heights on Windows are not whole pixels, and a fraction too little shows a scrollbar.
    const content = Array.from(el.children).reduce((sum, c) => sum + (c as HTMLElement).offsetHeight, onWindows ? 2 : 0);
    // The box's height when the panel is at its usual size, whatever size it is right now.
    const usual = el.clientHeight - (island.offsetHeight - PANEL_H);
    const need = Math.round(Math.min(MAX_EXTRA, Math.max(0, content - usual)));
    if (need !== asked.current) grow((asked.current = need));
  }, [ref, active, dep, grow]);
  useEffect(() => () => { if (asked.current) grow(0); }, [grow]);
}
const PANEL_H = 252;

const rowClass = "flex items-center gap-2.5 rounded-[12px] bg-white/[0.07] px-3 py-1 ring-1 ring-white/[0.12] ring-inset";

const clockFmt = new Intl.DateTimeFormat(undefined, { hour: "2-digit", minute: "2-digit", second: "2-digit" });
const dateFmt = new Intl.DateTimeFormat(undefined, { weekday: "short", month: "short", day: "numeric" });
const mmss = (s: number) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`;

const size = (mb: number) => (mb >= 1024 ? `${(mb / 1024).toFixed(1)} GB` : `${mb} MB`);

function Info({ open, stats, grow }: { open: boolean; stats: Stats | null; grow: (px: number) => void }) {
  const listBox = useRef<HTMLDivElement>(null);
  const [memory, setMemory] = useState<Memory | null>(null);
  const [now, setNow] = useState(() => new Date());
  const [left, setLeft] = useState<number | null>(null);
  // The clock and the timer readout only tick while the panel is open.
  useWhile(open, 1000, () => {
    setNow(new Date());
    call<number | null>("timer_remaining", undefined, null).then(setLeft);
  });
  const start = (min: number) => call<number>("timer_start", { secs: min * 60 }, min * 60).then(setLeft);
  const [event, setEvent] = useState<NextEvent | null>(null);
  useWhile(open, 30000, () => call<NextEvent>("next_event", undefined, sample.event).then(setEvent));
  const [showApps, setShowApps] = useState<false | "cpu" | "mem" | "disk">(false);
  const [storage, setStorage] = useState<Storage | null>(null);
  const rescan = useRef(false);
  const [apps, setApps] = useState<TopApp[]>([]);
  const [appNote, setAppNote] = useState("");
  useWhile(open && showApps === "cpu", 2000, () => call<TopApp[]>("top_apps", undefined, sample.apps).then(setApps));
  useWhile(open && showApps === "mem", 3000, () => call<Memory>("top_memory", undefined, sample.memory).then(setMemory));
  // Asks again every second while folders are still being measured, then stops.
  const measuring = !storage || storage.done < storage.todo || rescan.current;
  useWhile(open && showApps === "disk" && measuring, 1000, () => {
    const again = rescan.current;
    rescan.current = false;
    call<Storage>("storage_use", { rescan: again }, sample.storage).then(setStorage);
  });
  useGrow(listBox, open && (showApps === "mem" || showApps === "disk"), showApps === "disk" ? storage : memory, grow);

  if (showApps === "disk") {
    const most = storage?.folders[0]?.gb || 1;
    const scanning = !!storage && storage.done < storage.todo;
    const gb = (n: number) => (n >= 100 ? `${Math.round(n)} GB` : n >= 1 ? `${n.toFixed(1)} GB` : `${Math.round(n * 1024)} MB`);
    return (
      <div className="flex min-h-0 flex-1 flex-col gap-1.5 px-1">
        <div className="flex items-center justify-between gap-2 text-[11px] text-neutral-300">
          <span className="min-w-0 truncate" aria-live="polite">
            {appNote ||
              (storage
                ? `${gb(storage.free_gb)} free of ${gb(storage.total_gb)}${scanning ? ` · measuring ${storage.done} of ${storage.todo}…` : ""}`
                : "Loading…")}
          </span>
          <span className="flex shrink-0 gap-1">
            {!scanning && storage && <Pill label="Measure again" onClick={() => { rescan.current = true; setStorage({ ...storage, done: 0 }); }}>Rescan</Pill>}
            <Pill onClick={() => { setShowApps(false); setAppNote(""); }}>Back</Pill>
          </span>
        </div>
        <div ref={listBox} className="min-h-0 flex-1 overflow-y-auto overscroll-contain">
          <ul className="flex flex-col gap-1">
            {storage?.folders.map((f) => (
              <li key={f.path || f.name} className={`${rowClass} relative overflow-hidden`}>
                <span aria-hidden="true" className="absolute inset-y-0 left-0 origin-left bg-white/[0.09]" style={{ width: "100%", transform: `scaleX(${f.gb / most})` }} />
                <span className="relative min-w-0 flex-1 truncate text-[12px]" translate="no" title={f.path}>{f.name}</span>
                <span className="relative w-16 shrink-0 text-right font-mono text-[11px] tabular-nums">{gb(f.gb)}</span>
                <Pill label={`Show ${f.name} in Finder`} onClick={() => call("storage_reveal", { path: f.path }).catch((e) => setAppNote(String(e)))}>Show</Pill>
              </li>
            ))}
            {storage?.other_gb != null && (
              <li className={rowClass} title="macOS itself, other users, snapshots and space macOS can free by itself">
                <span className="min-w-0 flex-1 truncate text-[12px] text-neutral-300">System and everything else</span>
                <span className="w-16 shrink-0 text-right font-mono text-[11px] text-neutral-300 tabular-nums">{gb(storage.other_gb)}</span>
                <span className="invisible shrink-0" aria-hidden="true" inert><Pill onClick={() => {}}>Show</Pill></span>
              </li>
            )}
          </ul>
        </div>
      </div>
    );
  }

  if (showApps === "mem") {
    const most = memory?.apps[0]?.mem_mb || 1;
    return (
      <div className="flex min-h-0 flex-1 flex-col gap-1.5 px-1">
        <div className="flex items-center justify-between gap-2 text-[11px] text-neutral-300">
          <span className="min-w-0 truncate" aria-live="polite">
            {appNote || (memory ? `${memory.used_gb.toFixed(1)} of ${Math.round(memory.total_gb)} GB in use${memory.swap_gb >= 0.1 ? ` · ${memory.swap_gb.toFixed(1)} GB swapped to disk` : ""}` : "Loading…")}
          </span>
          <Pill onClick={() => { setShowApps(false); setAppNote(""); }}>Back</Pill>
        </div>
        <div ref={listBox} className="min-h-0 flex-1 overflow-y-auto overscroll-contain">
          <ul className="flex flex-col gap-1">
            {memory?.apps.map((a) => (
              <li key={a.name} className={`${rowClass} relative overflow-hidden`}>
                <span aria-hidden="true" className="absolute inset-y-0 left-0 origin-left bg-white/[0.09]" style={{ width: "100%", transform: `scaleX(${a.mem_mb / most})` }} />
                <span className="relative min-w-0 flex-1 truncate text-[12px]" translate="no">
                  {a.name}
                  {a.count > 1 && <span className="text-neutral-400"> · {a.count} processes</span>}
                </span>
                <span className="relative w-16 shrink-0 text-right font-mono text-[11px] tabular-nums">{size(a.mem_mb)}</span>
                {a.count === 1 ? (
                  <Pill label={`Quit ${a.name}`} onClick={() => confirmThen(`quit-${a.pid}`, setAppNote, `Press Quit again to quit ${a.name}`, () => call("quit_app", { pid: a.pid }).catch((e) => setAppNote(String(e))))}>Quit</Pill>
                ) : (
                  <span className="invisible shrink-0" aria-hidden="true" inert><Pill onClick={() => {}}>Quit</Pill></span>
                )}
              </li>
            ))}
          </ul>
        </div>
      </div>
    );
  }

  if (showApps) {
    return (
      <div className="flex min-h-0 flex-1 flex-col gap-1.5 px-1">
        <div className="flex items-center justify-between text-[11px] text-neutral-300">
          <span aria-live="polite">{appNote || "Busiest apps right now"}</span>
          <Pill onClick={() => setShowApps(false)}>Back</Pill>
        </div>
        <ul className="flex min-h-0 flex-1 flex-col gap-1 overflow-y-auto overscroll-contain">
          {apps.map((a) => (
            <li key={a.pid} className={rowClass}>
              <span className="min-w-0 flex-1 truncate text-[12px]" translate="no">{a.name}</span>
              <span className="w-12 shrink-0 text-right font-mono text-[11px] tabular-nums">{Math.round(a.cpu)}%</span>
              <span className="w-16 shrink-0 text-right font-mono text-[11px] text-neutral-300 tabular-nums">{a.mem_mb >= 1024 ? `${(a.mem_mb / 1024).toFixed(1)} GB` : `${a.mem_mb} MB`}</span>
              <Pill label={`Quit ${a.name}`} onClick={() => confirmThen(`quit-${a.pid}`, setAppNote, `Press Quit again to quit ${a.name}`, () => call("quit_app", { pid: a.pid }).catch((e) => setAppNote(String(e))))}>Quit</Pill>
            </li>
          ))}
        </ul>
      </div>
    );
  }

  return (
    <div className="-mt-1 flex min-h-0 flex-1 flex-col gap-2">
      <div className="flex items-baseline justify-between px-1 font-mono text-[13px] text-neutral-200 tabular-nums">
        <span>{clockFmt.format(now)}</span>
        <span>
          {stats?.battery_pct != null && <span className="mr-3 text-neutral-300">{batteryText(stats)}</span>}
          {dateFmt.format(now)}
        </span>
      </div>
      <div className="grid grid-cols-3 gap-2.5">
        <button type="button" className="rounded-[14px] text-left outline-none transition-colors hover:bg-white/[0.08] focus-visible:ring-2 focus-visible:ring-white/70" title="Show the busiest apps" onClick={() => setShowApps("cpu")}>
          <Tile label="CPU ›" value={stats ? `${Math.round(stats.cpu)}%` : "…"} />
        </button>
        <button type="button" className="rounded-[14px] text-left outline-none transition-colors hover:bg-white/[0.08] focus-visible:ring-2 focus-visible:ring-white/70" title="Show what is using memory" onClick={() => setShowApps("mem")}>
          <Tile label="MEM ›" value={stats ? `${Math.round(stats.mem)}%` : "…"} />
        </button>
        {onWindows ? <Tile label="Disk free" value={stats ? `${Math.round(stats.disk_free_gb)}G` : "…"} /> : (
          <button type="button" className="rounded-[14px] text-left outline-none transition-colors hover:bg-white/[0.08] focus-visible:ring-2 focus-visible:ring-white/70" title="Show what is using storage" onClick={() => setShowApps("disk")}>
            <Tile label="SSD free ›" value={stats ? `${Math.round(stats.disk_free_gb)}G` : "…"} />
          </button>
        )}
      </div>
      {event && event.access !== "denied" && (
        <div className="flex h-6 items-center gap-2 px-1 text-[12px] text-neutral-300">
          <span className="shrink-0">Next</span>
          {event.access === "ask" ? (
            <>
              <span className="mr-auto min-w-0 truncate text-neutral-400">Your next calendar event can show here.</span>
              <Pill onClick={() => { call("calendar_ask"); setTimeout(() => call<NextEvent>("next_event", undefined, sample.event).then(setEvent), 4000); }}>Allow</Pill>
            </>
          ) : event.title && event.start ? (
            <>
              <span className="shrink-0 font-mono text-white tabular-nums">{eventTime(event.start, now)}</span>
              <span className="mr-auto min-w-0 truncate text-neutral-100">{event.title}</span>
              {event.has_link && <Pill onClick={() => call("join_event")}>Join</Pill>}
            </>
          ) : (
            <span className="mr-auto text-neutral-400">Nothing in the next two days.</span>
          )}
        </div>
      )}
      <div className="flex items-center gap-2 px-1 text-[12px] text-neutral-300">
        <span className="mr-auto">Timer</span>
        {left == null ? (
          [5, 15, 25].map((m) => <Pill key={m} onClick={() => start(m)} label={`Start a ${m} minute timer`}>{m} min</Pill>)
        ) : (
          <>
            <span className="font-mono text-[13px] text-white tabular-nums">{mmss(left)} left</span>
            <Pill onClick={() => call("timer_cancel").then(() => setLeft(null))}>Cancel</Pill>
          </>
        )}
      </div>
    </div>
  );
}

// Stopping or quitting something takes two presses of the same button within 4 seconds.
let armed = { key: "", until: 0 };
function confirmThen(key: string, say: (s: string) => void, question: string, go: () => void) {
  if (armed.key === key && armed.until > Date.now()) {
    armed = { key: "", until: 0 };
    say("");
    go();
  } else {
    armed = { key, until: Date.now() + 4000 };
    say(question);
    setTimeout(() => armed.key === key && armed.until <= Date.now() && say(""), 4100);
  }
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

function batteryText(s: Stats) {
  const mark = s.battery_state === "charging" ? " charging" : s.battery_state === "battery" ? "" : " plugged in";
  return `${s.battery_pct}%${mark}`;
}

/** Pick a project folder, open a terminal or Claude Code in it, and see running sessions. */
function Dev({ open, grow }: { open: boolean; grow: (px: number) => void }) {
  const portsBox = useRef<HTMLDivElement>(null);
  const sessionsBox = useRef<HTMLDivElement>(null);
  const [projects, setProjects] = useState<Project[]>([]);
  const [dir, setDir] = useState(() => localStorage.getItem("island.dir") ?? "");
  const [sessions, setSessions] = useState<Session[] | null>(null);
  const [usage, setUsage] = useState<Usage | null>(null);
  const [error, setError] = useState("");
  const [view, setView] = useState<"sessions" | "ports" | "git">(() => (localStorage.getItem("island.dev") as "sessions") || "sessions");
  const [ports, setPorts] = useState<Ports | null>(null);
  const [git, setGit] = useState<Git | null | undefined>(undefined);

  useGrow(portsBox, open && view === "ports", ports, grow);
  useGrow(sessionsBox, open && view === "sessions", sessions, grow);

  const refresh = (v: typeof view) => {
    call<Project[]>("projects", undefined, sample.projects).then(setProjects);
    if (v === "sessions") {
      call<Session[]>("claude_sessions", undefined, sample.sessions).then(setSessions, (e) => { setSessions([]); setError(String(e)); });
      call<Usage | null>("claude_usage", undefined, sample.usage).then(setUsage);
    }
    if (v === "ports") call<Ports>("ports", undefined, sample.ports).then(setPorts);
  };
  useWhile(open, 5000, () => refresh(view));
  // Git and CI are read when the Git view opens or the folder changes, not on a timer.
  useEffect(() => {
    call("set_project", { dir: dir || null });
    if (!open || view !== "git") return;
    setGit(undefined);
    call<Git | null>("git_state", { dir: dir || null }, sample.git).then(setGit, (e) => { setGit(null); setError(String(e)); });
  }, [open, view, dir]);
  const pick = (v: typeof view) => { setView(v); setError(""); refresh(v); localStorage.setItem("island.dev", v); };

  const run = (cmd: string, args: Record<string, unknown>) => {
    setError("");
    call(cmd, args).catch((e) => setError(String(e)));
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-2 px-1">
      <div className="flex items-center gap-2">
        <label className="sr-only" htmlFor="dir">Folder</label>
        <select
          id="dir"
          name="folder"
          value={dir}
          onChange={(e) => { setDir(e.target.value); localStorage.setItem("island.dir", e.target.value); }}
          className="h-8 min-w-0 flex-1 appearance-none truncate rounded-full bg-white/[0.08] px-3.5 text-[13px] text-white ring-1 ring-white/[0.14] outline-none ring-inset focus-visible:ring-2 focus-visible:ring-white/60"
        >
          <option value="">Home folder</option>
          {projects.map((p) => <option key={p.path} value={p.path}>{p.name}</option>)}
        </select>
        <GlassButton size="sm" onClick={() => run("open_terminal", { dir: dir || null })}>Terminal</GlassButton>
        <GlassButton size="sm" onClick={() => run("launch_claude", { dir: dir || null })}>Claude</GlassButton>
      </div>

      <div className="flex items-center justify-between">
        <Seg label="Developer view" value={view} onChange={pick} options={[{ value: "sessions", label: "Claude" }, { value: "ports", label: "Ports" }, { value: "git", label: "Git" }]} />
        <span className="min-w-0 truncate pl-2 text-[11px] text-neutral-200" aria-live="polite">{error}</span>
      </div>

      {view === "ports" && (
        <div className="flex min-h-0 flex-1 flex-col gap-1.5">
          {ports && ports.lights.length > 0 && (
            <ul className="flex flex-wrap gap-x-3.5 gap-y-0.5 px-1 text-[11px] text-neutral-200">
              {ports.lights.map((l) => (
                <li key={l.port} className="flex items-center gap-1.5">
                  <span aria-hidden="true" className={`size-1.5 rounded-full ${l.up ? "bg-white" : "ring-1 ring-white/50 ring-inset"}`} />
                  {l.name} <span className="text-neutral-400">{l.up ? "up" : "down"}</span>
                </li>
              ))}
            </ul>
          )}
          <div ref={portsBox} className="min-h-0 flex-1 overflow-y-auto overscroll-contain">
          <ul className="flex flex-col gap-1">
            {ports?.ports.length === 0 && <li className="px-1 text-xs text-neutral-400">Nothing is listening on a port.</li>}
            {ports?.ports.map((p) => (
              <li key={`${p.pid}-${p.port}`} className={rowClass}>
                <span className="w-12 shrink-0 font-mono text-[12px] tabular-nums">{p.port}</span>
                <span className="min-w-0 flex-1 truncate text-[12px]" translate="no">{p.name}</span>
                <span className="shrink-0 text-[10px] text-neutral-400">{p.local_only ? "this Mac only" : "network"}</span>
                <Pill label={`Stop ${p.name} on port ${p.port}`} onClick={() => confirmThen(`stop-${p.pid}`, setError, `Press Stop again to stop ${p.name}`, () => call("stop_port", { pid: p.pid }).then(() => call<Ports>("ports", undefined, sample.ports).then(setPorts), (e) => setError(String(e))))}>Stop</Pill>
              </li>
            ))}
          </ul>
          </div>
        </div>
      )}

      {view === "git" && (
        <div className="flex min-h-0 flex-1 flex-col gap-1 px-1 text-[12px]">
          {git === undefined && <p className="text-xs text-neutral-400">Loading…</p>}
          {git === null && <p className="text-xs text-neutral-400">This folder is not a git repository. Pick a project above.</p>}
          {git && (
            <>
              <p className="truncate"><span className="font-mono" translate="no">{git.branch}</span><span className="text-neutral-300"> · {git.changed} changed · {git.ahead} ahead · {git.behind} behind</span></p>
              <p className="truncate text-neutral-200">{git.pr ? `Pull request ${git.pr}` : "No open pull request for this branch."}</p>
              <p className="truncate text-neutral-200">{git.run ? `${git.run.name}: ${git.run.status === "completed" ? git.run.conclusion : git.run.status.replace("_", " ")}` : "No CI runs found."}</p>
              <p className="text-[11px] text-neutral-400">A line appears under the notch when a run on this branch finishes.</p>
            </>
          )}
        </div>
      )}

      {view === "sessions" && usage && (usage.five_hour != null || usage.seven_day != null) && (
        <div className={`flex items-center gap-4 px-1 ${usage.age_secs > 600 ? "opacity-50" : ""}`} title={usage.age_secs > 600 ? "Last reported more than 10 minutes ago" : undefined}>
          <Meter label="5 hours" value={usage.five_hour} />
          <Meter label="Week" value={usage.seven_day} />
        </div>
      )}

      {view === "sessions" && (
      <div ref={sessionsBox} className="min-h-0 flex-1 overflow-y-auto overscroll-contain" aria-live="polite">
        {!error && sessions === null && <p className="px-1 text-xs text-neutral-400">Loading…</p>}
        {!error && sessions?.length === 0 && <p className="px-1 text-xs text-neutral-400">No Claude sessions running. Pick a folder and press Claude to start one.</p>}
        <ul className="flex flex-col gap-1.5">
          {sessions?.map((s) => (
            <li key={s.pid}>
              <button
                type="button"
                title="Bring this session's Terminal window to the front"
                onClick={() => run("focus_session", { pid: s.pid })}
                className="flex w-full items-center gap-2.5 rounded-[14px] bg-white/[0.07] px-3 py-1.5 text-left ring-1 ring-white/[0.12] outline-none ring-inset transition-colors hover:bg-white/[0.14] focus-visible:ring-2 focus-visible:ring-white/70"
              >
                <StatusDot status={s.status} />
                <span className="min-w-0 flex-1 truncate text-[13px]">{s.name || s.folder || "Session"}</span>
                <span className="max-w-24 shrink-0 truncate font-mono text-[11px] text-neutral-300">{s.folder}</span>
                <span className="w-12 shrink-0 text-right text-[11px] text-neutral-300">{s.status}</span>
              </button>
            </li>
          ))}
        </ul>
      </div>
      )}
    </div>
  );
}

function Meter({ label, value }: { label: string; value: number | null }) {
  const pct = value == null ? null : Math.max(0, Math.min(100, Math.round(value)));
  return (
    <div className="flex min-w-0 flex-1 items-center gap-2 text-[11px] text-neutral-300">
      <span className="shrink-0">{label}</span>
      <div className="h-1 flex-1 overflow-hidden rounded-full bg-white/15" role="meter" aria-label={`Claude usage, ${label}`} aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct ?? undefined}>
        <div className="h-full origin-left rounded-full bg-white" style={{ transform: `scaleX(${(pct ?? 0) / 100})` }} />
      </div>
      <span className="w-8 shrink-0 text-right font-mono text-white tabular-nums">{pct == null ? "–" : `${pct}%`}</span>
    </div>
  );
}

/** Monochrome status mark: filled and pulsing while working, hollow while waiting, dim when idle. */
function StatusDot({ status }: { status: string }) {
  const busy = /busy|running|working/i.test(status);
  const waiting = /wait|approval|input/i.test(status);
  return <span aria-hidden="true" className={`size-2 shrink-0 rounded-full ${busy ? "status-busy bg-white" : waiting ? "ring-[1.5px] ring-white ring-inset" : "bg-white/35"}`} />;
}

function ClipTab({ open }: { open: boolean }) {
  const [clips, setClips] = useState<Clip[]>([]);
  const [q, setQ] = useState("");
  const [copied, setCopied] = useState(false);
  const load = useCallback(() => call<Clip[]>("clip_list", undefined, sample.clips).then(setClips), []);
  useWhile(open, 2000, load);
  const shown = q ? clips.filter((c) => c.preview.toLowerCase().includes(q.toLowerCase())) : clips;

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-2 px-1">
      <div className="flex items-center gap-2">
        <input
          type="search"
          name="clip-search"
          aria-label="Search clipboard history"
          placeholder="Search copied text…"
          autoComplete="off"
          spellCheck={false}
          value={q}
          onChange={(e) => setQ(e.target.value)}
          className="h-7 min-w-0 flex-1 rounded-full bg-white/[0.08] px-3.5 text-[12px] text-white ring-1 ring-white/[0.14] outline-none ring-inset placeholder:text-neutral-400 focus-visible:ring-2 focus-visible:ring-white/60"
        />
        <span className="w-12 text-center text-[11px] text-neutral-200" aria-live="polite">{copied ? "Copied" : ""}</span>
        <Pill onClick={() => call("clip_clear").then(load)}>Clear</Pill>
      </div>
      <ul className="flex min-h-0 flex-1 flex-col gap-1 overflow-y-auto overscroll-contain">
        {shown.length === 0 && <li className="px-1 text-xs text-neutral-400">{clips.length ? "Nothing matches." : "Text you copy shows up here. Passwords from password managers are skipped."}</li>}
        {shown.map((c) => (
          <li key={c.id}>
            <button
              type="button"
              title="Copy again"
              onClick={() => call("clip_copy", { id: c.id }).then(() => { setCopied(true); setTimeout(() => setCopied(false), 1200); load(); })}
              className="block w-full truncate rounded-[10px] bg-white/[0.06] px-2.5 py-1 text-left font-mono text-[12px] text-neutral-100 outline-none transition-colors hover:bg-white/[0.14] focus-visible:ring-2 focus-visible:ring-white/70"
            >
              {c.preview}
            </button>
          </li>
        ))}
      </ul>
    </div>
  );
}

function Music({ open }: { open: boolean }) {
  const [np, setNp] = useState<NowPlaying | null | undefined>(undefined);
  const load = useCallback(() => call<NowPlaying | null>("media_state", undefined, sample.playing).then(setNp), []);
  useWhile(open, 2000, load);
  const send = (action: string) => np && call("media_cmd", { app: np.app, action }).then(() => setTimeout(load, 250));
  const [outs, setOuts] = useState<Output[]>([]);
  useWhile(open, 5000, () => call<Output[]>("audio_outputs", undefined, sample.outputs).then(setOuts));
  const output = outs.length > 1 && (
    <div className="flex items-center gap-2 text-[11px] text-neutral-300">
      <label htmlFor="out" className="shrink-0">Plays on</label>
      <select
        id="out"
        name="audio-output"
        value={outs.find((o) => o.current)?.id ?? ""}
        onChange={(e) => call<Output[]>("set_audio_output", { id: Number(e.target.value) }, outs).then(setOuts, () => {})}
        className="h-6 min-w-0 flex-1 appearance-none truncate rounded-full bg-white/[0.08] px-3 text-[11px] text-white ring-1 ring-white/[0.14] outline-none ring-inset focus-visible:ring-2 focus-visible:ring-white/60"
      >
        {outs.map((o) => <option key={o.id} value={o.id}>{o.name}</option>)}
      </select>
    </div>
  );

  if (np === undefined) return <p className="flex flex-1 items-center justify-center text-sm text-neutral-400">Loading…</p>;
  if (np === null) return <div className="flex flex-1 flex-col justify-between px-1"><p className="flex flex-1 items-center justify-center px-6 text-center text-sm text-neutral-400">Nothing is playing in Spotify or Music.</p>{output}</div>;
  const progress = np.duration > 0 ? Math.min(1, np.position / np.duration) : 0;

  return (
    <div className="flex flex-1 flex-col justify-between gap-2 px-1">
    <div className="flex items-center gap-4">
      {np.art_url ? (
        <img src={np.art_url} alt="" width={72} height={72} className="size-[72px] shrink-0 rounded-[14px] object-cover" />
      ) : (
        <div className="flex size-[72px] shrink-0 items-center justify-center rounded-[14px] bg-white/[0.08] text-2xl text-neutral-400 ring-1 ring-white/[0.14] ring-inset" aria-hidden="true">♪</div>
      )}
      <div className="flex min-w-0 flex-1 flex-col gap-2">
        <div>
          <p className="truncate text-[15px] font-semibold">{np.title}</p>
          <p className="truncate text-[12px] text-neutral-300">{np.artist} · <span translate="no">{np.app}</span></p>
        </div>
        <div className="flex items-center gap-2 font-mono text-[10px] text-neutral-300 tabular-nums">
          <span>{mmss(np.position)}</span>
          <div className="h-1 flex-1 overflow-hidden rounded-full bg-white/15">
            <div className="h-full origin-left bg-white" style={{ transform: `scaleX(${progress})` }} />
          </div>
          <span>{mmss(np.duration)}</span>
        </div>
        <div className="flex justify-center gap-2">
          <Pill wide onClick={() => send("previous")} label="Previous track">◀◀</Pill>
          <Pill wide onClick={() => send("playpause")} label={np.playing ? "Pause" : "Play"}>{np.playing ? "Pause" : "Play"}</Pill>
          <Pill wide onClick={() => send("next")} label="Next track">▶▶</Pill>
        </div>
      </div>
    </div>
    {output}
    </div>
  );
}

function Shelf({ version, onNotice }: { version: number; onNotice: (s: string) => void }) {
  const [items, setItems] = useState<ShelfItem[]>([]);
  useEffect(() => {
    call<ShelfItem[]>("shelf_list", undefined, sample.shelf).then(setItems);
  }, [version]);
  const act = (cmd: string, args?: Record<string, unknown>) => call<ShelfItem[]>(cmd, args, items).then((r) => Array.isArray(r) && setItems(r), (e) => onNotice(String(e)));

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-2 px-1">
      <div className="flex items-center justify-between text-[11px] text-neutral-300">
        <span>{items.length ? `Drag an item out to move it. Click its name to show it in ${fileManager}.` : ""}</span>
        {items.length > 0 && <Pill onClick={() => act("shelf_clear")}>Clear</Pill>}
      </div>
      {items.length === 0 && <p className="flex flex-1 items-center justify-center px-6 text-center text-sm text-neutral-400">{onWindows ? "Drag files to the top of the screen to hold them here." : "Drag files to the notch to hold them here."}</p>}
      <ul className="grid min-h-0 grid-cols-2 gap-1.5 overflow-y-auto overscroll-contain">
        {items.map((it) => <ShelfRow key={it.path} item={it} act={act} onNotice={onNotice} />)}
      </ul>
    </div>
  );
}

/** Calls `start` once the pointer has moved a little with the button down. */
function dragOnWindows(el: HTMLElement, start: () => void) {
  let from: [number, number] | null = null;
  const down = (e: PointerEvent) => { if (e.button === 0) from = [e.clientX, e.clientY]; };
  const move = (e: PointerEvent) => {
    if (!from || !(e.buttons & 1)) { from = null; return; }
    if (Math.hypot(e.clientX - from[0], e.clientY - from[1]) < 6) return;
    from = null;
    start();
  };
  el.addEventListener("pointerdown", down);
  window.addEventListener("pointermove", move);
  return () => { el.removeEventListener("pointerdown", down); window.removeEventListener("pointermove", move); };
}

function ShelfRow({ item, act, onNotice }: { item: ShelfItem; act: (cmd: string, args?: Record<string, unknown>) => void; onNotice: (s: string) => void }) {
  const ref = useRef<HTMLLIElement>(null);
  // Dragging the row starts a real drag of the file itself.
  useEffect(() => {
    if (!inTauri || !ref.current) return;
    if (onWindows) return dragOnWindows(ref.current, () => call("shelf_drag", { path: item.path }).catch((e) => onNotice(String(e))));
    return draggable(ref.current, { type: "file", path: item.path }, { onError: (e) => onNotice(String(e)) });
  }, [item.path, onNotice]);

  return (
    <li ref={ref} className="flex min-w-0 cursor-grab items-center gap-1 rounded-[12px] bg-white/[0.07] py-1 pr-1 pl-2.5 ring-1 ring-white/[0.12] ring-inset active:cursor-grabbing">
      <button type="button" title={`Show in ${fileManager}`} onClick={() => call("reveal", { path: item.path }).catch((e) => onNotice(String(e)))} className="min-w-0 flex-1 truncate rounded text-left text-[12px] outline-none focus-visible:ring-2 focus-visible:ring-white/70">
        {item.is_dir ? "▸ " : ""}{item.name}
      </button>
      {item.is_dir && <Pill onClick={() => call("launch_claude", { dir: item.path }).catch((e) => onNotice(String(e)))}>Claude</Pill>}
      <button type="button" aria-label={`Remove ${item.name} from the shelf`} onClick={() => act("shelf_remove", { path: item.path })} className="size-6 shrink-0 rounded-full text-neutral-300 outline-none hover:bg-white/15 hover:text-white focus-visible:ring-2 focus-visible:ring-white/70">×</button>
    </li>
  );
}

const moreViews = [{ value: "tools" as const, label: "Tools" }, { value: "settings" as const, label: "Settings" }, { value: "tabs" as const, label: "Tabs" }];

function More({ onPrompt, onTour, tabPrefs, setTabPrefs }: { onPrompt: (text: string) => void; onTour: () => void; tabPrefs: TabPrefs; setTabPrefs: (p: TabPrefs) => void }) {
  const [view, setView] = useState<"tools" | "settings" | "tabs">("tools");
  const [text, setText] = useState("");
  const [busy, setBusy] = useState(false);
  const [awake, setAwake] = useState(false);
  const [sw, setSw] = useState<Switches>({ login: false, shell_ping: false, usage: false, song: false, mic: true, shipyard: true });
  const [note, setNote] = useState("");

  useEffect(() => {
    call<boolean>("keep_awake_on", undefined, false).then(setAwake);
    call<Switches>("switches", undefined, sample.switches).then(setSw);
  }, []);

  const flip = (name: keyof Switches, on: boolean, done: string) => {
    setNote("");
    setSw((s) => ({ ...s, [name]: on }));
    call<Switches>("set_switch", { name, on }, { ...sw, [name]: on }).then(
      (s) => { setSw(s); setNote(on ? done : ""); },
      (e) => { setSw((s) => ({ ...s, [name]: !on })); setNote(String(e)); },
    );
  };
  const act = (cmd: string) => {
    setNote("");
    call(cmd).catch((e) => setNote(String(e)));
  };
  const row = { size: "sm", theme: "dark", color: "#8e8e93" } as const;

  const saveNote = () => call<string>("quick_note", { text }, "sample.md").then((f) => { setText(""); setNote(`Saved to ${f}`); }, (e) => setNote(String(e)));
  const startPrompter = () =>
    call<string | null>("clip_text", { id: 0 }, "This is sample prompter text. Copy your script, then press Prompter. It scrolls here, right under the camera, so you can read it while looking at the lens.").then((t) =>
      t ? (call("set_pinned", { on: true }), onPrompt(t)) : setNote("Copy your script first, then press Prompter."),
    );

  if (view === "tabs") {
    const move = (t: Tab, by: number) => {
      const order = [...tabPrefs.order];
      const i = order.indexOf(t);
      if (i + by < 0 || i + by >= order.length) return;
      [order[i], order[i + by]] = [order[i + by], order[i]];
      setTabPrefs({ ...tabPrefs, order });
    };
    return (
      <div className="flex min-h-0 flex-1 flex-col gap-1.5 px-1">
        <Seg label="More" value={view} onChange={setView} options={moreViews} />
        <ul className="grid min-h-0 flex-1 grid-cols-2 content-start gap-x-3 gap-y-1 overflow-y-auto overscroll-contain">
          {tabPrefs.order.map((t) => {
            const name = tabs.find((x) => x.value === t)!.label;
            const hidden = tabPrefs.hidden.includes(t);
            return (
              <li key={t} className="flex items-center gap-1 text-[12px]">
                <label className={`flex min-w-0 flex-1 items-center gap-2 ${t === "more" ? "text-neutral-400" : ""}`}>
                  <input
                    type="checkbox"
                    name={`show-${t}`}
                    className="size-3.5 accent-neutral-300"
                    checked={!hidden}
                    disabled={t === "more"}
                    onChange={(e) => setTabPrefs({ ...tabPrefs, hidden: e.target.checked ? tabPrefs.hidden.filter((h) => h !== t) : [...tabPrefs.hidden, t] })}
                  />
                  {name}
                </label>
                <Pill label={`Move ${name} earlier`} onClick={() => move(t, -1)}>◀</Pill>
                <Pill label={`Move ${name} later`} onClick={() => move(t, 1)}>▶</Pill>
              </li>
            );
          })}
        </ul>
      </div>
    );
  }

  if (view === "tools") {
    return (
      <div className="flex min-h-0 flex-1 flex-col gap-2 px-1">
        <div className="flex items-center justify-between">
          <Seg label="More" value={view} onChange={setView} options={moreViews} />
        </div>
        <form className="flex items-center gap-2" onSubmit={(e) => { e.preventDefault(); saveNote(); }}>
          <input
            type="text"
            name="quick-note"
            aria-label="Quick note"
            placeholder="Quick note, then Return…"
            autoComplete="off"
            value={text}
            onChange={(e) => setText(e.target.value)}
            className="h-7 min-w-0 flex-1 rounded-full bg-white/[0.08] px-3.5 text-[12px] text-white ring-1 ring-white/[0.14] outline-none ring-inset placeholder:text-neutral-400 focus-visible:ring-2 focus-visible:ring-white/60"
          />
          <Pill wide onClick={saveNote}>Save</Pill>
        </form>
        <div className="flex items-center gap-2">
          <Pill wide onClick={() => { setNote("Drag a box around the text or QR code."); call("grab_text").catch((e) => setNote(String(e))); }}>Grab Text</Pill>
          <Pill wide onClick={() => { if (busy) return; setBusy(true); setNote("Testing, about 15 seconds…"); call<string>("speed_test", undefined, "Down 412 Mbps, up 38 Mbps").then(setNote, (e) => setNote(String(e))).finally(() => setBusy(false)); }}>Speed Test</Pill>
          <Pill wide onClick={startPrompter}>Prompter</Pill>
        </div>
        <div className="flex items-center gap-2">
          <Pill wide onClick={() => act("toggle_dark_mode")}>Light / Dark</Pill>
          <Pill wide onClick={() => act("screenshot")}>Screenshot</Pill>
          <button
            type="button"
            aria-pressed={awake}
            onClick={() => { const on = !awake; setAwake(on); call<boolean>("set_keep_awake", { on }, on).then(setAwake, () => setAwake(false)); }}
            className={`h-7 shrink-0 rounded-full px-3.5 text-[12px] ring-1 outline-none ring-inset transition-colors focus-visible:ring-2 focus-visible:ring-white/70 ${awake ? "bg-white text-black ring-white" : "bg-white/[0.09] text-white ring-white/[0.16] hover:bg-white/[0.18]"}`}
          >
            Keep Awake {awake ? "On" : "Off"}
          </button>
        </div>
        <p className="min-h-4 text-[11px] text-neutral-200" aria-live="polite">{note}</p>
      </div>
    );
  }

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-2 px-1">
      <div className="flex items-center justify-between">
        <Seg label="More" value={view} onChange={setView} options={moreViews} />
        <span className="flex gap-2">
          <Pill wide onClick={onTour}>Walkthrough</Pill>
          <Pill wide onClick={() => act("quit")}>Quit Island</Pill>
        </span>
      </div>
      <div className="grid min-h-0 flex-1 grid-cols-2 content-start gap-x-4 gap-y-1.5 overflow-y-auto overscroll-contain">
        <Switch {...row} checked={sw.login} label="Start at login" onChange={(on) => flip("login", on, "Island will start the next time you log in.")} />
        <Switch {...row} checked={sw.shell_ping} label="Command pings" onChange={(on) => flip("shell_ping", on, "Added one line to your .zshrc. Open a new terminal window to start.")} />
        <Switch {...row} checked={sw.usage} label="Claude usage" onChange={(on) => flip("usage", on, "Added a status line to Claude Code. Limits appear after its next reply.")} />
        <Switch {...row} checked={sw.song} label="Song by the notch" onChange={(on) => flip("song", on, "macOS may ask to let Island control your music app.")} />
        <Switch {...row} checked={sw.mic} label="Offer the Mac's mic" onChange={(on) => flip("mic", on, "When headphones take over the mic, a line under the notch offers the Mac's own.")} />
        <Switch {...row} checked={sw.shipyard} label="Shipyard offers" onChange={(on) => flip("shipyard", on, "New downloads show Shipyard's suggestion under the notch, with a button to file them.")} />
      </div>
      <p className="min-h-4 truncate text-[11px] text-neutral-200" aria-live="polite" title={note}>{note}</p>
    </div>
  );
}

/** Scrolls copied text right under the camera, for reading while looking at the lens. */
function Prompter({ text, onDone }: { text: string; onDone: () => void }) {
  const [speed, setSpeed] = useState(28); // points per second
  const [paused, setPaused] = useState(false);
  const inner = useRef<HTMLDivElement>(null);
  const y = useRef(0);
  useEffect(() => {
    let last = performance.now();
    let id = requestAnimationFrame(function step(now) {
      const el = inner.current;
      if (el) {
        if (!paused) y.current = Math.min(y.current + ((now - last) / 1000) * speed, Math.max(0, el.scrollHeight - 40));
        el.style.transform = `translateY(${-y.current}px)`;
      }
      last = now;
      id = requestAnimationFrame(step);
    });
    return () => cancelAnimationFrame(id);
  }, [speed, paused]);

  return (
    <div className="island-body flex flex-col gap-2">
      <div className="prompter-window min-h-0 flex-1 overflow-hidden px-3">
        <div ref={inner} className="pt-10 text-center text-[19px] leading-[1.45] font-medium whitespace-pre-wrap will-change-transform">{text}</div>
      </div>
      <div className="flex items-center justify-center gap-2">
        <Pill wide onClick={() => setSpeed((s) => Math.max(8, s - 6))}>Slower</Pill>
        <Pill wide onClick={() => setPaused((p) => !p)}>{paused ? "Play" : "Pause"}</Pill>
        <Pill wide onClick={() => setSpeed((s) => Math.min(90, s + 6))}>Faster</Pill>
        <Pill wide onClick={() => { y.current = 0; }}>Restart</Pill>
        <Pill wide onClick={onDone}>Done</Pill>
      </div>
    </div>
  );
}

// Plain tiles, not glass: the page cannot see the desktop, so the native glass behind the
// page does the see-through and the tiles only add a faint fill and edge on top of it.
function Tile({ label, value }: { label: string; value: string }) {
  return (
    <div className="rounded-[14px] bg-white/[0.07] px-3.5 py-1.5 ring-1 ring-white/[0.14] ring-inset">
      <p className="text-[10px] font-semibold tracking-wider text-neutral-300">{label}</p>
      <p className="text-[21px] leading-7 font-semibold tabular-nums">{value}</p>
    </div>
  );
}
