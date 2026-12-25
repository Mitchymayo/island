import { useCallback, useEffect, useId, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { GlassButton } from "@/components/liquid-glass";
import { AgencyTab } from "./agency/Agency";
import { draggable } from "./vendor/dragout.js";
import { AnswerCard, ClipTab, Mirror, sampleCards, Sides, type Call, type Card } from "./panel/Extras";
import { Find } from "./panel/Find";
import { field, native } from "./panel/kit";
import { Downloads, Macs, SnapRow, useMacs, useYard } from "./panel/Links";
import { addTab, addTile, catalog, clean, fromOld, added, openOn, placeTab, placeTile, removeTab, removeTile, resizeTile, same, usual, whereIs, withNew, type Item, type Setup, type Tab, type TileId } from "./panel/layout";
import { Music, type NowPlaying } from "./panel/Player";
import { Day, EditHome, Minus, Places, Tiles, TileView, TimerRow, type Drawer } from "./panel/Tiles";
import { autoOpen } from "./Settings";

type Stats = { cpu: number; mem: number; down: number; up: number; disk_free_gb: number; battery_pct: number | null; battery_state: string };
type Layout = { drawn?: boolean; notch_w: number; notch_h: number; peek_w: number; ask_w: number };
type Project = { name: string; path: string };
type Session = { pid: number; name: string; folder: string; status: string; kind: string; id?: string };
type Activity = { file: string; added: number; removed: number };
type Usage = { five_hour: number | null; seven_day: number | null; five_hour_resets_at: number | null; seven_day_resets_at: number | null; age_secs: number };
type ShelfItem = { name: string; path: string; is_dir: boolean };
export const switchesOff = {
  login: false, shell_ping: false, usage: false, answers: false, song: false, lyrics_line: false, mic: true, shipyard: true, boardwalk: false, power: true, calls: true, to_shelf: false,
  notices: false, dictation: false, dictation_option: false, app_grid: true, menu_bar: false, face: false, hide_full: false, click_only: false, macs: true, drawn: true,
  yard: false, snap_keys: false, snap_drag: false, snap_restore: false,
};
export type Switches = typeof switchesOff;
export type NextEvent = { access: "ok" | "ask" | "denied"; title: string | null; start: number | null; has_link: boolean };
type Layout2 = Layout & { wing: number };
type Port = { pid: number; name: string; port: number; local_only: boolean };
type Ports = { lights: { name: string; port: number; up: boolean }[]; ports: Port[] };
type TopApp = { pid: number; name: string; cpu: number; mem_mb: number };
type Storage = { total_gb: number; free_gb: number; folders: { name: string; path: string; gb: number }[]; other_gb: number | null; done: number; todo: number };
type Memory = { used_gb: number; total_gb: number; swap_gb: number; apps: { pid: number; name: string; mem_mb: number; count: number }[] };
type Git = { branch: string; ahead: number; behind: number; changed: number; pr: string | null; run: { name: string; status: string; conclusion: string } | null };

const tabs: { value: Tab; label: string; icon: string }[] = [
  { value: "home", label: "Home", icon: "M3.5 10.5 12 4l8.5 6.500V20h-17z" },
  { value: "dev", label: "Dev", icon: "M8 7l-5 5 5 5M16 7l5 5-5 5" },
  { value: "music", label: "Music", icon: "M9 17.500V5.500L19.500 4v12M9 17.500a3 2.300 0 1 1-6 0 3 2.300 0 0 1 6 0zM19.500 16a3 2.300 0 1 1-6 0 3 2.300 0 0 1 6 0z" },
  { value: "clip", label: "Clip", icon: "M8.500 5H5.500v16h13V5h-3M8.500 3h7v4h-7z" },
  { value: "shelf", label: "Shelf", icon: "M3 14 6 4.500h12L21 14v5.500H3zM3 14h5.500l1.500 2.500h4l1.500-2.500H21" },
];
const labelOf = (t: Tab) => tabs.find((x) => x.value === t)!.label;
type DevView = "sessions" | "ports" | "git" | "agency";
const devViews: { value: DevView; label: string }[] = [{ value: "sessions", label: "Claude" }, { value: "agency", label: "Agency" }, { value: "ports", label: "Ports" }, { value: "git", label: "Git" }];

const inTauri = "__TAURI_INTERNALS__" in window;

/** The first-run walkthrough. Each step shows the real tab with a caption under it. */
const tour: { tab: Tab; dev?: DevView; edit?: boolean; title: string; text: string }[] = [
  { tab: "home", title: "Welcome to Island", text: "Rest the pointer on the notch, or click it, to open this panel. Control-Option-Space opens it from the keyboard." },
  { tab: "home", title: "Home", text: "Your Mac, music, next event, timer and tools, as tiles. The magnifying glass finds anything else." },
  { tab: "home", edit: true, title: "Make it yours", text: "The pencil changes it. Drag to move, press − to remove, + to add. Undo and Reset bring things back." },
  { tab: "dev", dev: "sessions", title: "Dev", text: "Pick a project, then open Terminal or Claude in it. Ports and Git are here too." },
  { tab: "dev", dev: "agency", title: "Agency", text: "Hand one prompt to up to 8 Claude sessions at once. The one waving needs you. Click it to open it." },
  { tab: "music", title: "Music", text: "Whatever is playing, in any app or browser. Lyrics and a slider for each app open under it." },
  { tab: "clip", title: "Clip", text: "What you copied. Click one to copy it again, pin it, or press × to remove it. Notes saves itself." },
  { tab: "shelf", title: "Shelf", text: "Drag files up to the notch to hold them here, then drag them out anywhere. Convert or AirDrop them from here." },
  { tab: "home", title: "Under the notch", text: "While closed, short lines appear there: a finished timer, a waiting Claude, an event. The sliders icon opens Settings." },
];

function loadSetup(): Setup {
  const read = (key: string) => { try { return JSON.parse(localStorage.getItem(key) ?? "null"); } catch { return null; } };
  const saved = read("island.setup");
  const had = Number(localStorage.getItem("island.added") ?? 0);
  localStorage.setItem("island.added", String(added.length));
  const now = saved ? clean(saved) : read("island.tiles") || read("island.tabs") ? fromOld(read("island.tiles"), read("island.tabs")) : null;
  if (!now) return usual;
  const all = withNew(now, had);
  localStorage.setItem("island.setup", JSON.stringify(all));
  return all;
}
/** Calls the Rust side. In a plain browser it resolves with the sample value instead. */
/** The web demo: the same panel in a browser, on sample data, with a drawn notch to hover. */
const demo = !inTauri && new URLSearchParams(location.search).has("demo");

export function call<T>(cmd: string, args?: Record<string, unknown>, sample?: T): Promise<T> {
  return inTauri ? invoke<T>(cmd, args) : Promise.resolve(sample as T);
}

const sample = {
  stats: { cpu: 17, mem: 49, down: 2400000, up: 310000, disk_free_gb: 599, battery_pct: 88, battery_state: "plugged" } as Stats,
  projects: [{ name: "island-rs", path: "/sample/island-rs" }, { name: "another-project", path: "/sample/another" }] as Project[],
  sessions: [
    { pid: 1, name: "Fix the login form", folder: "island-rs", status: "busy", kind: "interactive" },
    { pid: 2, name: "Write the release notes", folder: "another-project", status: "waiting", kind: "background" },
  ] as Session[],
  usage: { five_hour: 42, seven_day: 17, five_hour_resets_at: null, seven_day_resets_at: null, age_secs: 20 } as Usage,
  shelf: [
    { name: "report.pdf", path: "/sample/report.pdf", is_dir: false },
    { name: "island-rs", path: "/sample/island-rs", is_dir: true },
    { name: "a-very-long-file-name-that-needs-cutting.png", path: "/sample/long.png", is_dir: false },
  ] as ShelfItem[],
  switches: { ...switchesOff, shell_ping: true, usage: true } as Switches,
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
  const [tab, setTabRaw] = useState<Tab>(() => whereIs(localStorage.getItem("island.tab") ?? "")?.tab ?? "home");
  const [dev, setDevRaw] = useState<DevView>(() => devViews.find((v) => v.value === localStorage.getItem("island.dev"))?.value ?? (localStorage.getItem("island.tab") === "agency" ? "agency" : "sessions"));
  const setDev = useCallback((v: DevView) => { setDevRaw(v); localStorage.setItem("island.dev", v); }, []);
  const [find, setFind] = useState(false);
  // A tab picked by hand, a link or a drop wins over the one Island would open on.
  const pickedAt = useRef(0);
  const setTab = useCallback((t: Tab) => { pickedAt.current = Date.now(); setFind(false); setTabRaw(t); localStorage.setItem("island.tab", t); }, []);

  // What stands where. Every change can be undone, Reset included.
  const typingIn = useRef(false);
  const [setup, setSetupRaw] = useState(loadSetup);
  const [past, setPast] = useState<Setup[]>([]);
  const [edit, setEdit] = useState(false);
  const [sel, setSel] = useState<string | null>(null);
  const [said, setSaid] = useState("");
  const keep = (next: Setup) => { setSetupRaw(next); localStorage.setItem("island.setup", JSON.stringify(next)); };
  const change = (next: Setup, say = "", step = true) => { if (same(next, setup)) return; if (step) setPast([...past.slice(-49), setup]); keep(next); setSaid(say); };
  const undo = () => { const last = past.at(-1); if (!last) return; setPast(past.slice(0, -1)); keep(last); setSel(null); setSaid("Undone"); };
  const remove = (key: string) => {
    const [kind, id] = key.split(":");
    if (id === "home") return;
    change(kind === "tab" ? removeTab(setup, id as Tab) : removeTile(setup, id as TileId), "Removed. Undo brings it back.");
    setSel(null);
  };
  const move = (by: number) => {
    const [kind, id] = (sel ?? "").split(":");
    if (kind === "tab") change(placeTab(setup, id as Tab, setup.tabs.indexOf(id as Tab) + by));
    if (kind === "tile") change(placeTile(setup, id as TileId, setup.home.findIndex((x) => x.id === id) + by));
  };
  const startEdit = (t?: TileId) => { setTab("home"); setSel(t ? `tile:${t}` : null); setSaid(""); setEdit(true); };
  // A removed tab still opens when something needs it, like a drop on the Shelf. It stays in the row only that long.
  const shownTabs = (setup.tabs.includes(tab) || edit ? setup.tabs : [...setup.tabs, tab]).map((t) => tabs.find((x) => x.value === t)!);
  const goneTabs = setup.gone.map((t) => tabs.find((x) => x.value === t)!);
  const [wings, setWings] = useState<[number, boolean]>([0, false]);
  const [mirror, setMirror] = useState(false);
  const [onCall, setOnCall] = useState<Call | null>(null);
  // Questions from Claude Code. "Later" puts one aside; it stays open in the terminal.
  const [cards, setCards] = useState<Card[]>(() => (new URLSearchParams(location.search).has("cards") ? sampleCards : []));
  const [later, setLater] = useState<number[]>([]);
  const card = cards.find((c) => !later.includes(c.id));
  // Extra panel height a long list asked for. The native glass grows by the same amount.
  const [extra, setExtra] = useState(0);
  // Each view says how much more room it needs. The largest wins, so one that leaves never takes another's room.
  const needs = useRef(new Map<string, number>());
  const grow = useCallback<Grow>((px, who) => {
    if (px) needs.current.set(who, px); else needs.current.delete(who);
    setExtra(Math.max(0, ...needs.current.values()));
  }, []);
  const islandRef = useRef<HTMLDivElement>(null);
  const wasExtra = useRef(0);
  useLayoutEffect(() => {
    // The glass draws back a little faster than it grows.
    islandRef.current?.style.setProperty("--ms", extra < wasExtra.current ? "370ms" : "465ms");
    wasExtra.current = extra;
    call("set_panel_extra", { px: extra });
  }, [extra]);
  const [prompt, setPrompt] = useState<string | null>(null);
  // The walkthrough shows once. `tourAuto` plays it by itself (the demo launch).
  const [tourStep, setTourStep] = useState<number | null>(() => (inTauri && localStorage.getItem("island.tour") !== "1" ? 0 : null));
  const [tourAuto, setTourAuto] = useState(false);
  const endTour = useCallback(() => {
    localStorage.setItem("island.tour", "1");
    setTourStep(null);
    setEdit(false);
    setTourAuto(false);
    call("set_pinned", { on: false });
  }, []);
  useEffect(() => {
    if (new URLSearchParams(location.search).has("tour")) setTourStep(0);
    call<boolean>("tour_demo", undefined, false).then((demo) => { if (demo) { setTourStep(0); setTourAuto(true); } });
  }, []);
  useEffect(() => {
    if (tourStep == null) return;
    const step = tour[tourStep];
    setTabRaw(step.tab);
    setFind(false);
    setSel(null);
    if (step.dev) setDevRaw(step.dev);
    setEdit(!!step.edit);
    if (!tourAuto || !open) return;
    const id = setTimeout(() => (tourStep + 1 < tour.length ? setTourStep(tourStep + 1) : endTour()), 6500);
    return () => clearTimeout(id);
  }, [tourStep, tourAuto, open, endTour]);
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
  // While files are dragged over the panel: which third the pointer is on.
  const [dropSide, setDropSide] = useState<"shelf" | "airdrop" | "claude" | null>(null);
  const [shelfVersion, setShelfVersion] = useState(0);
  const [notice, setNotice] = useState("");

  useEffect(() => {
    if (!inTauri) return;
    const readLayout = () => invoke<Layout2>("layout").then(setLayout);
    readLayout();
    invoke<boolean>("is_expanded").then(setOpen);
    invoke<Card[]>("cards").then((c) => c && setCards(c));
    invoke("set_close_delay", { ms: closeDelay() });
    // The Claude shortcut works before the Dev tab has ever been opened.
    invoke("set_project", { dir: localStorage.getItem("island.dir") || null });
    const off = [
      listen<boolean>("island-expanded", (e) => setOpen(e.payload)),
      listen<Stats>("island-stats", (e) => setStats(e.payload)),
      listen<[string, number | null] | null>("island-peek", (e) => setPeek(e.payload)),
      listen<[number, string, string] | null>("island-ask", (e) => setAsk(e.payload)),
      listen<boolean>("island-attention", (e) => setAttention(e.payload)),
      listen<{ name: string; fraction: number; count: number } | null>("island-download", (e) => setDownload(e.payload)),
      listen<boolean>("island-held", (e) => setHeld(e.payload)),
      listen("island-layout", readLayout),
      listen<boolean>("island-drawn", (e) => setLayout((l) => ({ ...l, drawn: e.payload }))),
      listen<Call | null>("island-call", (e) => setOnCall(e.payload)),
      listen<Card[]>("island-cards", (e) => setCards(e.payload)),
      listen("island-shelf", () => setShelfVersion((v) => v + 1)),
      listen<string>("island-tab", (e) => { const to = whereIs(e.payload); if (!to) return; setEdit(false); if (to.dev) setDev(to.dev); setTab(to.tab); }),
      listen<boolean>("island-auto", (e) => localStorage.setItem("island.auto", e.payload ? "1" : "0")),
      listen("island-tour", () => { setTourStep(0); invoke("set_pinned", { on: true }); }),
      listen<[number, boolean]>("island-wings", (e) => setWings(e.payload)),
      listen("island-focus", () => setTimeout(() => islandRef.current?.querySelector<HTMLElement>("button, [tabindex]")?.focus(), 80)),
      getCurrentWebview().onDragDropEvent(async (e) => {
        const p = e.payload;
        if (p.type === "leave") return setDropSide(null);
        const side = (["shelf", "airdrop", "claude"] as const)[Math.max(0, Math.min(2, Math.floor((p.position.x / window.devicePixelRatio / window.innerWidth) * 3)))];
        if (p.type !== "drop") return setDropSide(side);
        setDropSide(null);
        setEdit(false);
        if (side === "claude" && p.paths.length === 1 && (await invoke<boolean>("is_dir", { path: p.paths[0] }))) {
          setTab("dev");
          invoke("launch_claude", { dir: p.paths[0] }).catch((err) => setNotice(String(err)));
        } else {
          await invoke("shelf_add", { paths: p.paths });
          setShelfVersion((v) => v + 1);
          setTab("shelf");
          if (side === "airdrop") invoke("shelf_airdrop", { paths: p.paths }).catch((err) => setNotice(String(err)));
          if (side === "claude") setNotice("Claude opens in one folder at a time, so these went to the shelf.");
        }
      }),
    ];
    return () => off.forEach((p) => p.then((f) => f()));
  }, []);

  useEffect(() => {
    if (!notice) return;
    const id = setTimeout(() => setNotice(""), 5000);
    return () => clearTimeout(id);
  }, [notice]);

  // Each time the panel opens it goes to what is happening, unless it was only just closed.
  const happening = useRef({ waiting: false, call: false, music: false, busy: false });
  happening.current = { waiting: attention, call: !!onCall, music: wings[1], busy: tourStep != null };
  const closedAt = useRef(0);
  const wasOpen = useRef(open);
  useEffect(() => {
    if (!open) { if (wasOpen.current) closedAt.current = Date.now(); wasOpen.current = false; setEdit(false); setFind(false); return; }
    wasOpen.current = true;
    const now = happening.current, from = Date.now();
    // A removed tab is not where the panel opens, unless something just asked for it.
    if (from - pickedAt.current > 1500) setTabRaw((t) => (setupRef.current.tabs.includes(t) ? t : "home"));
    if (!inTauri || !autoOpen() || now.busy || from - pickedAt.current < 1500 || from - closedAt.current < 10000) return;
    const to = openOn(setupRef.current, now);
    if (now.waiting && to === "dev") setDevRaw("sessions");
    setTabRaw(to);
    // With the song line switched off, Island has to ask whether something is playing.
    if (to === "home" && !now.call) call<NowPlaying | null>("media_state").then((m) => { if (m?.playing && pickedAt.current < from && Date.now() - from < 700) setTabRaw(openOn(setupRef.current, { ...now, music: true })); }, () => {});
  }, [open]);
  // Working in the panel counts as choosing where to be.
  const touch = () => { pickedAt.current = Date.now(); };

  // The camera never stays on behind a closed panel.
  useEffect(() => { if (!open) setMirror(false); }, [open]);

  // The panel is held open while a question shows, and let go after it.
  const asking = card?.id;
  useEffect(() => {
    if (asking == null) return;
    return () => { call("set_held", { on: false }); call("set_pinned", { on: false }); };
  }, [asking]);

  const setupRef = useRef(setup);
  setupRef.current = setup;
  const shownRef = useRef(shownTabs);
  shownRef.current = shownTabs;
  // While editing: arrows move what is selected, Delete removes it, Command-Z undoes, Escape finishes.
  const editKey = useRef<(e: KeyboardEvent) => boolean>(() => false);
  editKey.current = (e) => {
    if (!edit || card || (e.target as HTMLElement).matches?.("input, textarea, select")) return false;
    const by = { ArrowLeft: -1, ArrowUp: -1, ArrowRight: 1, ArrowDown: 1 }[e.key];
    const tile = setup.home.find((x) => `tile:${x.id}` === sel);
    if (by && e.shiftKey && tile) {
      const [w, h] = e.key === "ArrowLeft" || e.key === "ArrowRight" ? [tile.w + by, tile.h] : [tile.w, tile.h + by];
      const next = resizeTile(setup, tile.id, w, h), now = next.home.find((x) => x.id === tile.id)!;
      change(next, `${now.w} wide, ${now.h} tall`);
    } else if (by && sel) move(by);
    else if ((e.key === "Backspace" || e.key === "Delete") && sel) {
      // The next tile takes the focus, so the keyboard stays where it was.
      const at = setup.home.findIndex((x) => `tile:${x.id}` === sel);
      remove(sel);
      if (at >= 0) requestAnimationFrame(() => { const left = document.querySelectorAll<HTMLElement>(".tile-edit > button[aria-pressed]"); left[Math.min(at, left.length - 1)]?.focus(); });
    } else if (e.metaKey && e.key === "z") undo();
    else if (e.key === "Escape") setEdit(false);
    else return false;
    return true;
  };

  // Keyboard: Escape lets the panel close, Command-F searches, Command-1 to 5 pick a tab.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (editKey.current(e)) return e.preventDefault();
      if (e.metaKey && e.key === "f") { e.preventDefault(); setEdit(false); setFind(true); return; }
      if (e.key === "Escape") {
        setFind(false);
        (document.activeElement as HTMLElement | null)?.blur();
        setPrompt(null);
        setMirror(false);
        call("set_pinned", { on: false });
        call("set_held", { on: false });
      } else if (e.metaKey && e.key >= "1" && e.key <= String(shownRef.current.length)) {
        e.preventDefault();
        setEdit(false);
        setTab(shownRef.current[Number(e.key) - 1].value);
      }
    };
    // A text field in use keeps the panel open even if the pointer drifts away.
    const typing = (e: FocusEvent) => { if (!(e.target as HTMLElement).matches?.("input, textarea")) return; typingIn.current = e.type === "focusin"; call("set_pinned", { on: typingIn.current }); };
    window.addEventListener("keydown", onKey);
    window.addEventListener("focusin", typing);
    window.addEventListener("focusout", typing);
    return () => { window.removeEventListener("keydown", onKey); window.removeEventListener("focusin", typing); window.removeEventListener("focusout", typing); };
  }, [setTab]);

  // Two-finger swipe left or right moves one tab. macOS already applies the
  // natural-scrolling setting to these numbers.
  const swipe = useRef({ sum: 0, at: 0 });
  const onWheel = (e: React.WheelEvent) => {
    if (prompt != null || mirror || card || edit || find || (e.target as Element).closest(".slider") || Math.abs(e.deltaX) < Math.abs(e.deltaY) * 1.5) return;
    const now = performance.now();
    if (now - swipe.current.at < 420) return;
    swipe.current.sum += e.deltaX;
    if (Math.abs(swipe.current.sum) < 70) return;
    const i = shownTabs.findIndex((t) => t.value === tab) + (swipe.current.sum > 0 ? 1 : -1);
    swipe.current = { sum: 0, at: now };
    if (i >= 0 && i < shownTabs.length) setTab(shownTabs[i].value);
  };

  // The tools, for their tiles on Home and for search.
  const [awake, setAwake] = useState(false);
  const [drawer, setDrawer] = useState<Drawer>(null);
  const [detail, setDetail] = useState<false | "cpu" | "mem" | "disk" | "day" | "macs" | "yard">(false);
  const testing = useRef(false);
  useEffect(() => { if (open) call<boolean>("keep_awake_on", undefined, false).then(setAwake); else { setDrawer(null); setDetail(false); } }, [open]);
  const fail = (e: unknown) => setNotice(String(e));
  const tool = (t: TileId) => {
    setNotice("");
    switch (t) {
      case "awake": setAwake(!awake); call<boolean>("set_keep_awake", { on: !awake }, !awake).then((on) => { setAwake(on); }, (e) => { setAwake(awake); fail(e); }); break;
      case "grab": setNotice("Drag a box around the text or QR code."); call("grab_text").catch(fail); break;
      case "shot": call("screenshot").catch(fail); break;
      case "dark": call("toggle_dark_mode").catch(fail); break;
      case "apps": native("grid.toggle").catch(fail); break;
      case "mirror": call("set_pinned", { on: true }); setMirror(true); break;
      case "speed":
        if (testing.current) break;
        testing.current = true;
        setNotice("Testing the connection, about 15 seconds…");
        call<string>("speed_test", undefined, "Down 412 Mbps, up 38 Mbps").then(setNotice, fail).finally(() => { testing.current = false; });
        break;
      case "prompter":
        native<string | null>("clip.text", {}, "This is sample prompter text. Copy your script, then press Prompter. It scrolls here, right under the camera, so you can read it while looking at the lens.").then((text) => {
          if (!text) return setNotice("Copy your script first, then press Prompter.");
          call("set_pinned", { on: true });
          setPrompt(text);
        }, fail);
        break;
      // Not tools: these open on Home.
      case "timer": case "note": setTab("home"); setDetail(false); setDrawer(t); break;
      case "weather": case "world": setTab("home"); setDetail(false); setDrawer("city"); break;
      case "cpu": case "mem": case "disk": case "macs": case "yard": setTab("home"); setDetail(t); break;
      case "next": setTab("home"); setDetail("day"); break;
      case "windows": setTab("home"); setDetail(false); setDrawer("windows"); break;
      case "music": setTab("music"); break;
      case "usage": setDev("sessions"); setTab("dev"); break;
      default: change(addTile(setup, t)); setTab("home");
    }
  };
  const openSettings = (page?: string) => { if (inTauri) call("open_settings", { page: page ?? null }).catch(fail); else window.open(`?settings=${page ?? ""}`); };
  const [shelfCount, setShelfCount] = useState(0);
  useEffect(() => { if (open) call<ShelfItem[]>("shelf_list", undefined, sample.shelf).then((l) => setShelfCount(l.length)); }, [open, shelfVersion]);
  const [muted, setMuted] = useState(false);
  useEffect(() => setMuted(false), [onCall?.bundle]);

  // A text box that goes away while it has the keyboard may not say so. Without this the panel would stay open.
  useEffect(() => {
    if (!typingIn.current || document.activeElement?.matches("input, textarea")) return;
    typingIn.current = false;
    if (!mirror && prompt == null && tourStep == null) call("set_pinned", { on: false });
  });
  const covered = prompt != null || !!card || mirror;
  const top = Math.max(layout.notch_h, 28);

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
      {/* A screen without a notch gets a drawn one, so there is something to see and point at. */}
      {inTauri && <div className="drawn" data-show={!!layout.drawn} aria-hidden="true" style={{ width: layout.notch_w }} />}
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

      <Sides bits={wings[0]} music={wings[1]} hidden={open || !!peek || !!ask} wing={layout.wing} notch={layout.notch_w} height={top} attention={attention} call={onCall} />

      <div className="island" data-open={open} data-held={held} inert={!open} ref={islandRef} onWheel={onWheel} onPointerDownCapture={touch} onPointerEnter={demo ? () => clearTimeout(demoTimer.current) : undefined} onPointerLeave={demo ? (e) => e.pointerType === "mouse" && demoSoon(false, 300) : undefined} style={{ "--extra": `${extra}px` } as React.CSSProperties}>
        {prompt != null ? (
          <Prompter text={prompt} onDone={() => { setPrompt(null); call("set_pinned", { on: false }); }} />
        ) : card ? (
          <div className="island-body flex flex-col"><AnswerCard key={card.id} open={open} grow={grow} card={card} more={cards.length - later.filter((id) => cards.some((c) => c.id === id)).length - 1} onLater={() => setLater([...later, card.id])} /></div>
        ) : mirror ? (
          <Mirror onDone={() => { setMirror(false); call("set_pinned", { on: false }); }} />
        ) : null}
        <div className={covered ? "hidden" : "island-body flex flex-col gap-3"}>
          {!covered && <>
          {cards.length > 0 && <button type="button" onClick={() => setLater([])} className="-mb-1.5 rounded-full bg-white px-3 py-0.5 text-center text-[11px] font-medium text-black outline-none [text-shadow:none] focus-visible:ring-2 focus-visible:ring-white/70">Claude is still waiting for {cards.length === 1 ? "an answer" : `${cards.length} answers`}</button>}
          <nav aria-label="Island" className={`flex shrink-0 items-center px-1 ${edit ? "gap-2.5" : "gap-1"}`}>
            {shownTabs.map((t) => {
              const on = edit ? sel === `tab:${t.value}` : !find && tab === t.value;
              return (
                <span key={t.value} className="relative">
                  <button
                    type="button" aria-label={t.value === "shelf" && shelfCount ? `Shelf, items: ${shelfCount}` : t.label} title={edit ? `${t.label}: ◀ ▶ move it` : t.label} aria-current={on && !edit ? "page" : undefined} aria-pressed={edit ? on : undefined}
                    onClick={() => (edit ? setSel(`tab:${t.value}`) : setTab(t.value))}
                    className={`flex h-[30px] items-center gap-1.5 rounded-full px-2.5 text-[12px] font-semibold outline-none transition-colors focus-visible:ring-2 focus-visible:ring-white/70 ${edit ? "ring-1 ring-white/[0.2] ring-inset" : ""} ${on ? "bg-white text-black [text-shadow:none]" : "text-neutral-200 hover:bg-white/[0.13] hover:text-white"}`}
                  >
                    <NavIcon d={t.icon} />
                    {on && !edit && <span>{t.label}</span>}
                    {t.value === "shelf" && shelfCount > 0 && !edit && <span className="text-[11px] tabular-nums">{shelfCount}</span>}
                  </button>
                  {edit && t.value !== "home" && <Minus name={`the ${t.label} tab`} onClick={() => remove(`tab:${t.value}`)} />}
                </span>
              );
            })}
            <span className="flex-1" />
            <NavButton label="Search" on={find} onClick={() => { setEdit(false); setFind(!find); }} d="M10.500 4a6.500 6.500 0 1 0 0 13 6.500 6.500 0 0 0 0-13M15.500 15.500 20.500 20.500" />
            <NavButton label={edit ? "Done" : "Customize"} on={edit} onClick={() => (edit ? setEdit(false) : startEdit())} d="M4 20l1-4.500L16 4.500l3.500 3.500L8.500 19z" />
            <NavButton label="Settings" onClick={() => openSettings()} d="M3 7.500h9M17.500 7.500H21M15 4.500v6M3 16.500h3.500M12 16.500h9M9 13.500v6" />
          </nav>
          {/* Floats over the bottom edge, so a message never moves what is under the pointer. */}
          <p className="notice" data-show={!!notice} aria-live="polite">{notice}</p>

          {onCall && !edit && !find && (
            <div className="-my-1 flex h-9 shrink-0 items-center gap-2 rounded-[14px] bg-white/[0.07] pr-1 pl-3 text-[12px] ring-1 ring-white/[0.14] ring-inset">
              <span className="min-w-0 flex-1 truncate">On a call{onCall.name && <span className="text-neutral-300"> in {onCall.name}</span>}</span>
              <Pill onClick={() => native("mic.mute", { on: !muted }).then(() => setMuted(!muted), fail)}>{muted ? "Unmute" : "Mute"}</Pill>
              <Pill onClick={() => call("call_open").catch(fail)}>Open</Pill>
            </div>
          )}
          {find && <Find open={open} grow={grow} setup={setup} tabs={tabs} acts={{
            tab: (t) => { if (setup.gone.includes(t)) change(addTab(setup, t)); setTab(t); },
            tool: (t) => { setFind(false); tool(t); },
            add: (t) => { change(addTile(setup, t)); setNotice(`${catalogName(t)} is on Home.`); },
            remove: (t) => { change(removeTile(setup, t)); setNotice(`${catalogName(t)} is off Home.`); },
            settings: openSettings,
          }} />}
          {tab === "home" && !find && (
            <Home
              open={open} stats={stats} grow={grow} squeeze={`${!!onCall}-${attention}`} setup={setup} awake={awake} detail={detail} setDetail={setDetail} drawer={drawer} setDrawer={setDrawer} onNotice={setNotice} onTool={tool} onEdit={startEdit}
              editor={edit && ((view) => <EditHome view={view} items={setup.home} gone={goneTabs} sel={sel} said={said} canUndo={past.length > 0} canReset={!same(setup, usual)} acts={{
                select: setSel, move, remove, undo,
                place: (id, to, first) => change(placeTile(setup, id, to), "", first),
                size: (id, w, h, first) => change(resizeTile(setup, id, w, h), `${w} wide, ${h} tall`, first),
                addTile: (id) => { change(addTile(setup, id)); setSel(`tile:${id}`); },
                addTab: (t) => { change(addTab(setup, t)); setSel(`tab:${t}`); },
                reset: () => { change(usual, "Back to how it came. Undo brings yours back."); setSel(null); },
                done: () => setEdit(false),
              }} />)}
            />
          )}
          {tab === "dev" && !find && <div className="-my-1 px-1"><Seg label="Developer view" value={dev} onChange={setDev} options={devViews} /></div>}
          {tab === "dev" && !find && dev !== "agency" && <Dev open={open} grow={grow} view={dev} />}
          </>}
          {/* Kept while other tabs or a question show, so a rewrite or launch under way is not lost. */}
          <AgencyTab open={open && tab === "dev" && dev === "agency" && !covered && !find} grow={grow} />
          {!covered && <>
          {tab === "clip" && !find && <ClipTab open={open} grow={grow} onNotice={setNotice} />}
          {tab === "music" && !find && <Music open={open} grow={grow} onNotice={setNotice} />}
          {tab === "shelf" && !find && <ShelfTab open={open} grow={grow} version={shelfVersion} onNotice={setNotice} onCount={setShelfCount} />}
          </>}
        </div>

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
            <div data-on={dropSide === "shelf"}>Keep on the Shelf</div>
            <div data-on={dropSide === "airdrop"}>AirDrop</div>
            <div data-on={dropSide === "claude"}>Open folder in Claude</div>
          </div>
        )}
      </div>
    </div>
  );
}

/** Puts the cursor in a box that just appeared, without the page scrolling to it. */
export const focusStill = (el: HTMLInputElement | null) => el?.focus({ preventScroll: true });
const catalogName = (t: TileId) => catalog[t].name;
function NavIcon({ d }: { d: string }) {
  return <svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d={d} /></svg>;
}
function NavButton({ label, d, on, onClick }: { label: string; d: string; on?: boolean; onClick: () => void }) {
  return <button type="button" aria-label={label} title={label} aria-pressed={on} onClick={onClick} className={`flex h-[30px] items-center rounded-full px-2 outline-none transition-colors focus-visible:ring-2 focus-visible:ring-white/70 ${on ? "bg-white text-black [text-shadow:none]" : "text-neutral-200 hover:bg-white/[0.13] hover:text-white"}`}><NavIcon d={d} /></button>;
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

/** Asks for extra panel height, by name. 0 gives it back. */
export type Grow = (px: number, who: string) => void;
/**
 * Grows the panel so a scrolling box fits its content without scrolling, up to MAX_EXTRA,
 * and gives the room back on leaving. `ref` is the scrolling box; its children are the content.
 */
export function useGrow(ref: React.RefObject<HTMLElement | null>, active: boolean, dep: unknown, grow: Grow) {
  const who = useId();
  useLayoutEffect(() => {
    const el = ref.current;
    const island = el?.closest<HTMLElement>(".island");
    if (!active || !el || !island) {
      grow(0, who);
      return;
    }
    const content = Array.from(el.children).reduce((sum, c) => sum + (c as HTMLElement).offsetHeight, 0);
    // The box's height when the panel is at its usual size, whatever size it is right now.
    const usual = el.clientHeight - (island.offsetHeight - PANEL_H);
    grow(Math.round(Math.min(MAX_EXTRA, Math.max(0, content - usual))), who);
  }, [ref, active, dep, grow, who]);
  useEffect(() => () => grow(0, who), [grow, who]);
}
const PANEL_H = 252;

const rowClass = "flex items-center gap-2.5 rounded-[12px] bg-white/[0.07] px-3 py-1 ring-1 ring-white/[0.12] ring-inset";

const clockFmt = new Intl.DateTimeFormat(undefined, { hour: "2-digit", minute: "2-digit", second: "2-digit" });
const dateFmt = new Intl.DateTimeFormat(undefined, { weekday: "short", month: "short", day: "numeric" });
export const mmss = (s: number) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`;

const size = (mb: number) => (mb >= 1024 ? `${(mb / 1024).toFixed(1)} GB` : `${mb} MB`);

type HomeProps = {
  open: boolean; stats: Stats | null; grow: Grow; squeeze: string; setup: Setup; awake: boolean; editor: false | ((view: (x: Item) => ReactNode) => ReactNode);
  detail: false | "cpu" | "mem" | "disk" | "day" | "macs" | "yard"; setDetail: (d: HomeProps["detail"]) => void; drawer: Drawer; setDrawer: (d: Drawer) => void;
  onNotice: (s: string) => void; onTool: (t: TileId) => void; onEdit: (t: TileId) => void;
};
function Home({ open, stats, grow, squeeze, setup, awake, editor, detail: showApps, setDetail: setShowApps, drawer, setDrawer, onNotice, onTool, onEdit }: HomeProps) {
  const listBox = useRef<HTMLDivElement>(null);
  const [memory, setMemory] = useState<Memory | null>(null);
  const [left, setLeft] = useState<number | null>(null);
  // The timer readout only ticks while the panel is open.
  useWhile(open, 1000, () => {
    call<number | null>("timer_remaining", undefined, null).then(setLeft);
  });
  const start = (min: number, label: string) => call<number>("timer_start", { secs: min * 60, label }, min * 60).then(setLeft);
  const [text, setText] = useState("");
  const home = useRef<HTMLDivElement>(null);
  const [event, setEvent] = useState<NextEvent | null>(null);
  useWhile(open, 30000, () => call<NextEvent>("next_event", undefined, sample.event).then(setEvent));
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

  const [macs, setMacs] = useMacs(open);
  const [yard, readYard] = useYard(open);

  // Home and its editor take the height they need.
  useGrow(home, open && !showApps, `${JSON.stringify(setup)}-${!!editor}-${drawer}-${squeeze}`, grow);
  useEffect(() => {
    if (!open || showApps !== "day") return;
    grow(90, "day");
    return () => grow(0, "day");
  }, [open, showApps, grow]);

  // A row opened or closed above the tiles: they slide from where they were, in step with the glass.
  const tilesBox = useRef<HTMLDivElement>(null);
  const tilesAt = useRef<number | null>(null);
  useLayoutEffect(() => {
    const el = tilesBox.current;
    const at = el?.offsetTop ?? null, from = tilesAt.current;
    tilesAt.current = at;
    if (!el || at == null || from == null || from === at || matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    el.animate([{ transform: `translateY(${from - at}px)` }, { transform: "none" }], { duration: at > from ? 465 : 370, delay: 12, fill: "backwards", easing: getComputedStyle(document.documentElement).getPropertyValue("--spring").trim() || "ease-out" });
  });
  const cancel = () => call("timer_cancel").then(() => setLeft(null));
  const data = { open, stats, event, left, awake, macs, yard };
  if (editor) {
    const off = () => {};
    const acts = { detail: off, notice: off, day: off, drawer: off, tool: off, edit: off, start: off, cancel: off };
    return <div ref={home} className="-mt-1.5 min-h-0 flex-1 overflow-y-auto overscroll-contain">{editor((x) => <TileView item={x} {...data} acts={acts} />)}</div>;
  }
  if (showApps === "macs") return <Macs open={open} grow={grow} macs={macs} setMacs={setMacs} onBack={() => setShowApps(false)} />;
  if (showApps === "yard") return <Downloads open={open} grow={grow} yard={yard} read={readYard} onBack={() => setShowApps(false)} />;
  if (showApps === "day") return <Day open={open} onBack={() => setShowApps(false)} />;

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

  const toggle = (d: Drawer) => setDrawer(drawer === d ? null : d);
  const save = () => { if (text.trim()) call<string>("quick_note", { text }, "sample.md").then((f) => { setText(""); setDrawer(null); onNotice(`Saved to ${f}`); }, (e) => onNotice(String(e))); };
  const has = (t: TileId) => setup.home.some((x) => x.id === t);
  return (
    <div ref={home} className="min-h-0 flex-1 overflow-y-auto overscroll-contain">
      <div className="flex flex-col gap-2 px-1 pb-0.5">
        {drawer && <div key={drawer} className="drawer">
        {drawer === "timer" && <TimerRow left={left == null ? null : left >= 3600 ? `${Math.floor(left / 3600)}:${mmss(left % 3600).padStart(5, "0")}` : mmss(left)} start={start} cancel={cancel} />}
        {drawer === "windows" && <SnapRow onNotice={onNotice} onClose={() => setDrawer(null)} />}
        {drawer === "city" && <Places weather={has("weather") || !has("world")} world={has("world")} onDone={() => setDrawer(null)} />}
        {drawer === "note" && (
          <form className="flex items-center gap-2" onSubmit={(e) => { e.preventDefault(); save(); }}>
            <input type="text" name="quick-note" aria-label="Quick note" placeholder="Quick note, then Return…" autoComplete="off" ref={focusStill} value={text} onChange={(e) => setText(e.target.value)} className={`h-7 min-w-0 flex-1 rounded-full px-3.5 text-[12px] ${field}`} />
            <Pill wide onClick={save}>Save</Pill>
            <Pill onClick={() => setDrawer(null)}>Close</Pill>
          </form>
        )}
        </div>}
        <div ref={tilesBox}><Tiles {...data} items={setup.home} acts={{ start, cancel, detail: setShowApps, notice: onNotice, day: () => setShowApps("day"), drawer: toggle, tool: onTool, edit: onEdit }} /></div>
        {!setup.home.length && <p className="px-6 py-10 text-center text-sm text-neutral-300">Home is empty. Press the pencil to add tiles.</p>}
      </div>
    </div>
  );
}

// Stopping or quitting something takes two presses of the same button within 4 seconds.
let armed = { key: "", until: 0 };
export function confirmThen(key: string, say: (s: string) => void, question: string, go: () => void) {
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

/** Pick a project folder, open a terminal or Claude Code in it, and see running sessions. */
function Dev({ open, grow, view }: { open: boolean; grow: Grow; view: "sessions" | "ports" | "git" }) {
  const portsBox = useRef<HTMLDivElement>(null);
  const sessionsBox = useRef<HTMLDivElement>(null);
  const [projects, setProjects] = useState<Project[]>([]);
  const [dir, setDir] = useState(() => localStorage.getItem("island.dir") ?? "");
  const [sessions, setSessions] = useState<Session[] | null>(null);
  const [usage, setUsage] = useState<Usage | null>(null);
  const [edits, setEdits] = useState<Record<string, Activity>>({});
  const [error, setError] = useState("");
  const [ports, setPorts] = useState<Ports | null>(null);
  const [git, setGit] = useState<Git | null | undefined>(undefined);

  useGrow(portsBox, open && view === "ports", ports, grow);
  useGrow(sessionsBox, open && view === "sessions", sessions, grow);

  const refresh = (v: typeof view) => {
    call<Project[]>("projects", undefined, sample.projects).then(setProjects);
    if (v === "sessions") {
      call<Session[]>("claude_sessions", undefined, sample.sessions).then(setSessions, (e) => { setSessions([]); setError(String(e)); });
      call<Record<string, Activity>>("agent_edits", undefined, {}).then((e) => setEdits(e ?? {}));
      call<Usage | null>("claude_usage", undefined, sample.usage).then(setUsage);
    }
    if (v === "ports") call<Ports>("ports", undefined, sample.ports).then(setPorts);
  };
  useWhile(open, 5000, () => refresh(view));
  useEffect(() => { setError(""); if (open) refresh(view); }, [view]);
  // Git and CI are read when the Git view opens or the folder changes, not on a timer.
  useEffect(() => {
    call("set_project", { dir: dir || null });
    if (!open || view !== "git") return;
    setGit(undefined);
    call<Git | null>("git_state", { dir: dir || null }, sample.git).then(setGit, (e) => { setGit(null); setError(String(e)); });
  }, [open, view, dir]);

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

      {error && <p className="truncate px-1 text-[11px] text-neutral-200" role="alert" title={error}>{error}</p>}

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
                <span className="shrink-0 text-[11px] text-neutral-300">{p.local_only ? "this Mac only" : "network"}</span>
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
                <span className="min-w-0 flex-1 truncate text-[13px]">{s.name || s.folder || "Session"}{s.id && edits[s.id] && <span className="block truncate font-mono text-[11px] text-neutral-300" translate="no">{edits[s.id].file} +{edits[s.id].added} −{edits[s.id].removed}</span>}</span>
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

/** Files held at the notch, and what to do with the ones in Downloads. */
function ShelfTab({ open, grow, version, ...rest }: { open: boolean; grow: Grow; version: number; onNotice: (s: string) => void; onCount: (n: number) => void }) {
  const [view, setView] = useState<"files" | "yard">("files");
  const [yard, readYard] = useYard(open);
  const seen = useRef(version);
  // Something was just dropped on the notch: show it.
  useEffect(() => { if (seen.current !== version) { seen.current = version; setView("files"); } }, [version]);
  const n = yard?.offers?.length ?? 0;
  return (
    <div className="flex min-h-0 flex-1 flex-col gap-1.5">
      <Seg label="Shelf" value={view} onChange={setView} options={[{ value: "files", label: "Files" }, { value: "yard", label: n ? `Shipyard ${n}` : "Shipyard" }]} />
      {view === "files" ? <Shelf version={version} {...rest} /> : <Downloads open={open} grow={grow} yard={yard} read={readYard} />}
    </div>
  );
}

function Shelf({ version, onNotice, onCount }: { version: number; onNotice: (s: string) => void; onCount: (n: number) => void }) {
  const [items, setItems] = useState<ShelfItem[]>([]);
  useEffect(() => {
    call<ShelfItem[]>("shelf_list", undefined, sample.shelf).then(setItems);
  }, [version]);
  // What the last Remove or Clear took off, so Undo can put it back.
  const [taken, setTaken] = useState<string[]>([]);
  useEffect(() => onCount(items.length), [items, onCount]);
  const act = (cmd: string, args?: Record<string, unknown>) => {
    const after = cmd === "shelf_clear" ? [] : cmd === "shelf_remove" ? items.filter((i) => i.path !== args?.path) : items;
    call<ShelfItem[]>(cmd, args, after).then((r) => { if (!Array.isArray(r)) return; setTaken(items.filter((i) => !r.some((x) => x.path === i.path)).map((i) => i.path)); setItems(r); }, (e) => onNotice(String(e)));
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-2 px-1">
      <div className="flex items-center justify-between text-[11px] text-neutral-300">
        <span>{taken.length > 0 ? "Removed. The file itself stays." : items.length ? "Drag one out to use it." : ""}</span>
        <span className="flex gap-1">
          {taken.length > 0 && <Pill label="Put back what was removed" onClick={() => call<ShelfItem[]>("shelf_add", { paths: taken }, sample.shelf).then((r) => { setItems(r); setTaken([]); }, (e) => onNotice(String(e)))}>Undo</Pill>}
          <Pill label="Put the clipboard on the shelf" onClick={() => act("shelf_paste")}>Paste</Pill>
          {items.length > 0 && <Pill label="AirDrop everything on the shelf" onClick={() => call("shelf_airdrop", { paths: null }).catch((e) => onNotice(String(e)))}>AirDrop</Pill>}
          {items.length > 0 && <Pill onClick={() => act("shelf_clear")}>Clear</Pill>}
        </span>
      </div>
      {items.length === 0 && <p className="flex flex-1 items-center justify-center px-6 text-center text-sm text-neutral-400">Drag files to the notch to hold them here.</p>}
      <ul className="grid min-h-0 grid-cols-2 gap-1.5 overflow-y-auto overscroll-contain">
        {items.map((it) => <ShelfRow key={it.path} item={it} act={act} onNotice={onNotice} />)}
      </ul>
    </div>
  );
}

function ShelfRow({ item, act, onNotice }: { item: ShelfItem; act: (cmd: string, args?: Record<string, unknown>) => void; onNotice: (s: string) => void }) {
  const ref = useRef<HTMLLIElement>(null);
  // What the file can become. Shown in place of its name after a press on ⋯.
  const [into, setInto] = useState<string[] | null>(null);
  // Dragging the row starts a real macOS drag of the file itself.
  useEffect(() => {
    if (!inTauri || !ref.current) return;
    return draggable(ref.current, { type: "file", path: item.path }, { onError: (e) => onNotice(String(e)) });
  }, [item.path, onNotice]);

  return (
    <li ref={ref} className="flex min-w-0 cursor-grab items-center gap-1 rounded-[12px] bg-white/[0.07] py-1 pr-1 pl-2.5 ring-1 ring-white/[0.12] ring-inset active:cursor-grabbing">
      {into ? (
        <span className="flex min-w-0 flex-1 flex-wrap gap-1">
          {into.map((t) => <Pill key={t} label={`Convert ${item.name} to ${t}`} onClick={() => { setInto(null); act("shelf_convert", { path: item.path, to: t }); }}>{t}</Pill>)}
          <Pill label={`AirDrop ${item.name}`} onClick={() => { setInto(null); call("shelf_airdrop", { paths: [item.path] }).catch((e) => onNotice(String(e))); }}>AirDrop</Pill>
        </span>
      ) : <button type="button" title="Show in Finder" onClick={() => call("reveal", { path: item.path }).catch((e) => onNotice(String(e)))} className="min-w-0 flex-1 truncate rounded text-left text-[12px] outline-none focus-visible:ring-2 focus-visible:ring-white/70">
        {item.is_dir ? "▸ " : ""}{item.name}
      </button>}
      {!item.is_dir && <button type="button" aria-label={`Convert or send ${item.name}`} aria-expanded={!!into} onClick={() => (into ? setInto(null) : call<string[]>("convert_targets", { path: item.path }, ["png", "jpeg", "pdf"]).then(setInto))} className="size-6 shrink-0 rounded-full text-neutral-300 outline-none hover:bg-white/15 hover:text-white focus-visible:ring-2 focus-visible:ring-white/70">⋯</button>}
      {item.is_dir && <Pill onClick={() => call("launch_claude", { dir: item.path }).catch((e) => onNotice(String(e)))}>Claude</Pill>}
      <button type="button" aria-label={`Remove ${item.name} from the shelf`} onClick={() => act("shelf_remove", { path: item.path })} className="size-6 shrink-0 rounded-full text-neutral-300 outline-none hover:bg-white/15 hover:text-white focus-visible:ring-2 focus-visible:ring-white/70">×</button>
    </li>
  );
}

/** How long the panel waits after the pointer leaves, in milliseconds. */
export const closeDelay = () => Number(localStorage.getItem("island.close")) || 300;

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
