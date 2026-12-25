/** The settings window: every switch in one place, each with a line on what it does. */
import { useEffect, useState } from "react";
import { emit, listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { call, closeDelay, switchesOff, type Switches } from "./App";
import { Slider } from "./panel/kit";

type Row = { key: keyof Switches | "auto"; name: string; why: string; done?: string };
export const settings: { id: string; name: string; items: Row[] }[] = [
  { id: "general", name: "General", items: [
    { key: "login", name: "Start at login", why: "Island is there when you turn on the Mac." },
    { key: "auto", name: "Open on what is happening", why: "Music opens the player, a waiting Claude opens Dev. Off, Island opens where you left it." },
    { key: "click_only", name: "Open on click only", why: "Resting the pointer on the notch no longer opens the panel." },
    { key: "hide_full", name: "Hide in full screen", why: "Island stays out of sight while an app fills the screen." },
    { key: "menu_bar", name: "Menu bar item", why: "The Mac's numbers and controls are in the menu bar too." },
  ] },
  { id: "notch", name: "Under the Notch", items: [
    { key: "drawn", name: "Draw a notch where there is none", why: "On another monitor, a desktop Mac or with the lid closed. It follows the pointer from screen to screen." },
    { key: "song", name: "Song by the notch", why: "A new song gets a line, and small bars move while it plays." },
    { key: "lyrics_line", name: "Lyrics under the notch", why: "The words come from lrclib.net, which gets the song's title, artist and length." },
    { key: "power", name: "Power and headphones", why: "Charging, a low battery, headphones and a nearly full disk get a line." },
    { key: "notices", name: "Other apps' notifications", why: "They show under the notch, with an Open button, instead of in the corner." },
    { key: "calls", name: "Call timer", why: "A call shows how long it has been going." },
    { key: "mic", name: "Offer the Mac's mic", why: "When headphones take over the mic, a line offers the Mac's own." },
    { key: "shipyard", name: "Shipyard under the notch", why: "A new download gets a line with its new name or folder, and a button to do it. Needs Shipyard in Extras." },
  ] },
  { id: "claude", name: "Claude", items: [
    { key: "answers", name: "Answer from the notch", why: "Allow or deny a command without finding the terminal. Adds hooks to Claude Code's settings; switching it off removes them.", done: "Added. New Claude sessions ask here and in the terminal." },
    { key: "usage", name: "Claude usage", why: "How much of your limits is used. Adds a status line to Claude Code; switching it off removes it.", done: "Added. Limits appear after Claude's next reply." },
    { key: "macs", name: "Other Macs", why: "A line says when Claude on another Mac needs you. Add Macs with the Other Macs tile on Home." },
    { key: "shell_ping", name: "Command pings", why: "Says when a long command ends. Adds one line to your .zshrc; switching it off removes it.", done: "Added. Open a new terminal window to start." },
    { key: "face", name: "Face by the notch", why: "It watches the pointer, thinks while Claude works and looks up when Claude waits." },
  ] },
  { id: "windows", name: "Windows", items: [
    { key: "snap_keys", name: "Window shortcuts", why: "Control-Option with an arrow for a half, U I J K for a corner, D F G for a third, E T for two thirds, Return to fill, C to center, Delete to put it back. Add Command to an arrow for the next screen." },
    { key: "snap_drag", name: "Snap by dragging to an edge", why: "A side is a half, a corner a quarter, the top fills the screen, the bottom a third.", done: "On. If two previews show, turn off macOS's own in System Settings, Desktop & Dock, Windows." },
    { key: "snap_restore", name: "Old size when dragged away", why: "A snapped window gets the size it had before when you drag it out." },
  ] },
  { id: "extras", name: "Extras", items: [
    { key: "dictation", name: "Hold Fn to dictate", why: "Hold the key, talk, let go. The text is typed where you were. It stays on this Mac." },
    { key: "dictation_option", name: "Use right Option instead", why: "For dictation, when Fn already does something else." },
    { key: "app_grid", name: "Apps on Shift-Command-Space", why: "Shows every app." },
    { key: "yard", name: "Shipyard: sort downloads", why: "Suggests a clear name and a folder for each document, and finds extra copies and finished installers. Nothing moves until you click. macOS asks once about the folder.", done: "On. Open the Shipyard tile to see what there is." },
    { key: "to_shelf", name: "Catch new files", why: "Downloads and screenshots land on the Shelf. macOS asks once about each folder." },
  ] },
];
const inTauri = "__TAURI_INTERNALS__" in window;
export const autoOpen = () => localStorage.getItem("island.auto") !== "0";

export default function Settings() {
  const asked = new URLSearchParams(location.search).get("settings") ?? "";
  const [page, setPage] = useState(() => (settings.some((p) => p.id === asked) ? asked : "general"));
  const [sw, setSw] = useState<Switches>(switchesOff);
  const [auto, setAuto] = useState(autoOpen);
  const [delay, setDelay] = useState(closeDelay);
  const [note, setNote] = useState("");
  useEffect(() => {
    document.documentElement.classList.add("settings");
    const read = () => call<Switches>("switches", undefined, { ...switchesOff, usage: true }).then(setSw);
    read();
    const onKey = (e: KeyboardEvent) => { if (inTauri && (e.key === "Escape" || (e.metaKey && e.key === "w"))) { e.preventDefault(); getCurrentWindow().close(); } };
    window.addEventListener("keydown", onKey);
    window.addEventListener("focus", read);
    const off = inTauri ? listen<string>("settings-page", (e) => settings.some((p) => p.id === e.payload) && setPage(e.payload)) : null;
    return () => { window.removeEventListener("keydown", onKey); window.removeEventListener("focus", read); off?.then((f) => f()); };
  }, []);
  const flip = (r: Row, on: boolean) => {
    setNote("");
    if (r.key === "auto") { setAuto(on); localStorage.setItem("island.auto", on ? "1" : "0"); if (inTauri) emit("island-auto", on); return; }
    const key = r.key;
    setSw((s) => ({ ...s, [key]: on }));
    call<Switches>("set_switch", { name: key, on }, { ...sw, [key]: on }).then((s) => { setSw(s); setNote(on ? (r.done ?? "") : ""); }, (e) => { setSw((s) => ({ ...s, [key]: !on })); setNote(String(e)); });
  };
  const now = settings.find((p) => p.id === page)!;
  const plain = "h-8 rounded-lg bg-white/[0.1] px-3.5 text-[13px] outline-none hover:bg-white/[0.18] focus-visible:ring-2 focus-visible:ring-white/70";
  return (
    <div className="flex h-full bg-[#1f1f1f] text-white [text-shadow:none]">
      <nav aria-label="Settings pages" className="flex w-44 shrink-0 flex-col gap-1 bg-[#181818] p-3">
        {settings.map((p) => <button key={p.id} type="button" aria-current={p.id === page ? "page" : undefined} onClick={() => { setPage(p.id); setNote(""); }} className={`h-9 rounded-lg px-3 text-left text-[13px] outline-none focus-visible:ring-2 focus-visible:ring-white/70 ${p.id === page ? "bg-white/[0.16] font-semibold" : "text-neutral-200 hover:bg-white/[0.08]"}`}>{p.name}</button>)}
      </nav>
      <main className="flex min-w-0 flex-1 flex-col px-6 py-4">
        <h1 className="pb-1 text-[18px] font-semibold">{now.name}</h1>
        <div className="min-h-0 flex-1 overflow-y-auto overscroll-contain">
          {now.items.map((r) => {
            const on = r.key === "auto" ? auto : sw[r.key];
            return (
              <button key={r.key} type="button" role="switch" aria-checked={on} onClick={() => flip(r, !on)} className="flex w-full items-center gap-5 rounded-lg border-b border-white/[0.1] px-1 py-2.5 text-left outline-none focus-visible:ring-2 focus-visible:ring-white/70 focus-visible:ring-inset">
                <span className="min-w-0 flex-1"><span className="block text-[13px] font-medium">{r.name}</span><span className="block text-[12px] leading-[1.4] text-pretty text-neutral-300">{r.why}</span></span>
                <span aria-hidden="true" className={`flex h-[22px] w-[38px] shrink-0 items-center rounded-full p-[3px] transition-colors ${on ? "bg-white" : "bg-white/25"}`}><span className={`size-4 rounded-full transition-transform ${on ? "translate-x-4 bg-black" : "bg-white"}`} /></span>
              </button>
            );
          })}
          {page === "windows" && <p className="px-1 py-3 text-[12px] leading-[1.4] text-neutral-300">All three need Accessibility. While the District app is open, Island leaves them to it. Quit other window apps, such as Rectangle, before you turn these on.</p>}
          {page === "general" && (
            <>
              <div className="flex items-center gap-4 px-1 py-3 text-[13px]"><span className="shrink-0 font-medium">Close after</span><Slider label="Time before the panel closes" value={delay} min={100} max={2000} step={100} text={`${delay / 1000} seconds`} onChange={(ms) => { setDelay(ms); localStorage.setItem("island.close", String(ms)); call("set_close_delay", { ms }); }} /><span className="w-10 shrink-0 text-right font-mono text-[12px] tabular-nums">{delay / 1000} s</span></div>
              <p className="px-1 pb-3 text-[12px] leading-[1.4] text-neutral-300">To change tiles and tabs, open Island and press the pencil. A right-click on a tile works too.</p>
              <div className="flex gap-2 px-1 pb-2"><button type="button" className={plain} onClick={() => { if (inTauri) emit("island-tour"); }}>Show the Walkthrough</button><button type="button" className={plain} onClick={() => call("quit")}>Quit Island</button></div>
            </>
          )}
        </div>
        <p className="min-h-5 pt-1 text-[12px] text-neutral-200" aria-live="polite">{note}</p>
      </main>
    </div>
  );
}
