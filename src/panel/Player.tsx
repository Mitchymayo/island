/** The Music tab: the player for any app, synced lyrics, and a volume for each app. */
import { useCallback, useEffect, useRef, useState } from "react";
import { call, mmss, Seg, useGrow, useWhile } from "../App";
import { field, Glyph, native, Round, row, Slider } from "./kit";

export type NowPlaying = { app: string; bundle: string; playing: boolean; title: string; artist: string; album: string; art_url: string; position: number; duration: number; shuffle: number | null; repeat: number | null };
type Output = { id: number; name: string; current: boolean };
type Line = { at: number; text: string };
type AppSound = { bundle: string; name: string; level: number; playing: boolean; icon: string };
type Mac = { level: number | null; muted: boolean; device: string };
type View = "player" | "lyrics" | "volume";

export const samplePlaying: NowPlaying = { app: "Music", bundle: "com.apple.Music", playing: true, title: "Sample Song Title", artist: "Sample Artist", album: "Sample Album", art_url: "", position: 62, duration: 214, shuffle: 1, repeat: 1 };
const sampleLines: Line[] = ["First sample line", "Second sample line, a little longer", "Third sample line", "", "Fourth sample line", "Fifth sample line"].map((text, i) => ({ at: 40 + i * 8, text }));
const sampleOuts: Output[] = [{ id: 1, name: "MacBook Pro Speakers", current: true }, { id: 2, name: "Headphones", current: false }];
const sampleApps: AppSound[] = [["Music", 0.6, true], ["Browser", 1.4, true], ["Video call", 1, true], ["Chat", 0, false]].map(([name, level, playing]) => ({ bundle: String(name), name: String(name), level: Number(level), playing: Boolean(playing), icon: "" }));

/** Reads what is playing every two seconds and moves the clock along in between. */
export function useNowPlaying(open: boolean) {
  const [np, setNp] = useState<NowPlaying | null | undefined>(undefined);
  const load = useCallback(() => call<NowPlaying | null>("media_state", undefined, samplePlaying).then(setNp), []);
  useWhile(open, 2000, load);
  useWhile(open && !!np?.playing, 250, () => setNp((n) => n && { ...n, position: n.duration ? Math.min(n.duration, n.position + 0.25) : n.position + 0.25 }));
  const send = (action: string, value?: number) => call("media_cmd", { action, value: value ?? null }).then(() => setTimeout(load, 300));
  return { np, send, setNp };
}

export function Music({ open, grow, onNotice }: { open: boolean; grow: (px: number) => void; onNotice: (s: string) => void }) {
  const [view, setView] = useState<View>(() => (localStorage.getItem("island.music") as View) || "player");
  const { np, send, setNp } = useNowPlaying(open);
  const [outs, setOuts] = useState<Output[]>([]);
  useWhile(open && view !== "lyrics", 5000, () => call<Output[]>("audio_outputs", undefined, sampleOuts).then(setOuts));

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-2 px-1">
      <div className="flex items-center justify-between gap-2">
        <Seg label="Music view" value={view} onChange={(v) => { setView(v); localStorage.setItem("island.music", v); }} options={[{ value: "player", label: "Player" }, { value: "lyrics", label: "Lyrics" }, { value: "volume", label: "Volume" }]} />
        {view !== "lyrics" && outs.length > 1 && (
          <select
            name="audio-output" aria-label="Play sound on" value={outs.find((o) => o.current)?.id ?? ""}
            onChange={(e) => call<Output[]>("set_audio_output", { id: Number(e.target.value) }, outs).then(setOuts, (err) => onNotice(String(err)))}
            className={`h-6 min-w-0 max-w-48 appearance-none truncate rounded-full px-3 text-[11px] ${field}`}
          >
            {outs.map((o) => <option key={o.id} value={o.id}>{o.name}</option>)}
          </select>
        )}
      </div>
      {view === "volume" ? <Volumes open={open} grow={grow} onNotice={onNotice} /> : np === undefined ? (
        <p className="flex flex-1 items-center justify-center text-sm text-neutral-400">Loading…</p>
      ) : np === null ? (
        <p className="flex flex-1 items-center justify-center px-6 text-center text-sm text-neutral-400">Nothing is playing. Music, Spotify and videos in a browser all show here.</p>
      ) : view === "lyrics" ? <Lyrics np={np} seek={(at) => { setNp({ ...np, position: at }); send("seek", at); }} /> : <Player np={np} send={send} setNp={setNp} />}
    </div>
  );
}

function Player({ np, send, setNp }: { np: NowPlaying; send: (a: string, v?: number) => void; setNp: (n: NowPlaying) => void }) {
  // While the bar is dragged it follows the pointer; the player jumps once, on letting go.
  const [drag, setDrag] = useState<number | null>(null);
  const at = drag ?? np.position;
  const letGo = () => { if (drag == null) return; setNp({ ...np, position: drag }); send("seek", drag); setDrag(null); };
  return (
    <div className="flex min-h-0 flex-1 items-center gap-4">
      <button type="button" aria-label={`Open ${np.app || "the player"}`} onClick={() => call("media_open")} className="size-[92px] shrink-0 overflow-hidden rounded-[16px] bg-white/[0.08] text-3xl text-neutral-400 ring-1 ring-white/[0.14] outline-none ring-inset focus-visible:ring-2 focus-visible:ring-white/70">
        {np.art_url ? <img src={np.art_url} alt="" width={92} height={92} className="size-full object-cover" /> : <span aria-hidden="true">♪</span>}
      </button>
      <div className="flex min-w-0 flex-1 flex-col gap-1">
        <p className="truncate text-[15px] leading-5 font-semibold" title={np.title}>{np.title}</p>
        <p className="truncate text-[12px] text-neutral-300">{[np.artist, np.app].filter(Boolean).join(" · ")}</p>
        {np.duration > 0 && (
          <div className="flex items-center gap-2 font-mono text-[11px] text-neutral-300 tabular-nums" onPointerUp={letGo} onKeyUp={letGo}>
            <span>{long(at)}</span>
            <Slider label="Position in the song" value={Math.min(at, np.duration)} max={np.duration} step={1} text={`${long(at)} of ${long(np.duration)}`} onChange={setDrag} />
            <span>-{long(Math.max(0, np.duration - at))}</span>
          </div>
        )}
        <div className="flex items-center justify-center gap-1.5">
          {np.shuffle != null && <Round label="Shuffle" on={np.shuffle > 1} onClick={() => { const v = np.shuffle! > 1 ? 1 : 3; setNp({ ...np, shuffle: v }); send("shuffle", v); }}><Glyph name="shuffle" size={14} /></Round>}
          <Round label="Previous track" onClick={() => send("previous")}><Glyph name="previous" /></Round>
          <Round big label={np.playing ? "Pause" : "Play"} onClick={() => { setNp({ ...np, playing: !np.playing }); send("playpause"); }}><Glyph name={np.playing ? "pause" : "play"} size={22} /></Round>
          <Round label="Next track" onClick={() => send("next")}><Glyph name="next" /></Round>
          {np.repeat != null && <Round label={np.repeat === 2 ? "Repeat one song" : np.repeat === 3 ? "Repeat all" : "Repeat"} on={np.repeat > 1} onClick={() => { const v = np.repeat === 1 ? 3 : np.repeat === 3 ? 2 : 1; setNp({ ...np, repeat: v }); send("repeat", v); }}><Glyph name="repeat" size={14} /></Round>}
        </div>
      </div>
    </div>
  );
}
/** Videos can run past an hour. */
const long = (s: number) => (s >= 3600 ? `${Math.floor(s / 3600)}:${mmss(s % 3600).padStart(5, "0")}` : mmss(s));

function Lyrics({ np, seek }: { np: NowPlaying; seek: (at: number) => void }) {
  const [found, setFound] = useState<Line[] | null>(null);
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    let gone = false;
    setFound(null);
    call<Line[]>("lyrics", { title: np.title, artist: np.artist, duration: np.duration }, sampleLines).then((l) => !gone && setFound(l), () => !gone && setFound([]));
    return () => { gone = true; };
  }, [np.title, np.artist]);
  const now = found ? found.reduce((last, l, i) => (l.at <= np.position + 0.25 ? i : last), -1) : -1;
  useEffect(() => {
    const el = box.current?.children[Math.max(0, now)] as HTMLElement | undefined;
    if (el && box.current) box.current.scrollTo({ top: el.offsetTop - box.current.clientHeight / 2 + el.offsetHeight / 2, behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth" });
  }, [now, found]);
  if (!found) return <p className="flex flex-1 items-center justify-center text-sm text-neutral-400">Looking for the words…</p>;
  if (!found.length) return <p className="flex flex-1 items-center justify-center px-6 text-center text-sm text-neutral-400">No synced lyrics for this one.</p>;
  return (
    <div ref={box} className="lyrics relative min-h-0 flex-1 overflow-y-auto overscroll-contain text-center">
      {found.map((l, i) => (
        <button key={i} type="button" aria-current={i === now} onClick={() => seek(l.at)} className={`block w-full rounded-lg px-3 py-0.5 text-[15px] leading-6 font-semibold outline-none transition-colors focus-visible:ring-2 focus-visible:ring-white/70 ${i === now ? "text-white" : "text-white/40 hover:text-white/70"}`}>{l.text || "♪"}</button>
      ))}
    </div>
  );
}

function Volumes({ open, grow, onNotice }: { open: boolean; grow: (px: number) => void; onNotice: (s: string) => void }) {
  const [apps, setApps] = useState<AppSound[] | null>(null);
  const [mac, setMac] = useState<Mac | null>(null);
  const [bright, setBright] = useState<number | null>(null);
  const box = useRef<HTMLDivElement>(null);
  const touched = useRef(0);
  // What the Mac says is ignored for a moment after a slider moves, so it does not jump back.
  const calm = (go: () => void) => { if (Date.now() - touched.current > 1500) go(); };
  useWhile(open, 2000, () => {
    native<AppSound[]>("sound.apps", {}, sampleApps).then((a) => calm(() => setApps(a)));
    native<Mac>("sound.mac", {}, { level: 0.6, muted: false, device: "MacBook Pro Speakers" }).then((m) => calm(() => setMac(m)));
    native<number | null>("bright.get", {}, 0.7).then((b) => calm(() => setBright(b)));
  });
  useGrow(box, open, `${apps?.length}-${bright == null}-${mac?.level == null}`, grow);
  const before = useRef<Record<string, number>>({});
  const set = (a: AppSound, level: number) => {
    touched.current = Date.now();
    setApps((l) => l && l.map((x) => (x.bundle === a.bundle ? { ...x, level } : x)));
    native("sound.set", { bundle: a.bundle, level }).catch((e) => { touched.current = 0; onNotice(String(e)); });
  };
  return (
    <div ref={box} className="min-h-0 flex-1 overflow-y-auto overscroll-contain">
      <ul className="flex flex-col gap-1">
        {mac?.level != null && <li className={`${row} h-9`}><span className="w-28 shrink-0 truncate text-[12px]">This Mac</span><Slider label="The Mac's volume" value={mac.muted ? 0 : mac.level} onChange={(level) => { touched.current = Date.now(); setMac({ ...mac, level, muted: level === 0 }); native("sound.set_mac", { level }); }} /><Percent v={mac.muted ? 0 : mac.level} /></li>}
        {bright != null && <li className={`${row} h-9`}><span className="w-28 shrink-0 truncate text-[12px]">Brightness</span><Slider label="Screen brightness" value={bright} onChange={(level) => { touched.current = Date.now(); setBright(level); native("bright.set", { level }); }} /><Percent v={bright} /></li>}
        {apps?.map((a) => (
          <li key={a.bundle} className={`${row} h-9`}>
            <button type="button" aria-label={a.level === 0 ? `Unmute ${a.name}` : `Mute ${a.name}`} aria-pressed={a.level === 0} onClick={() => { if (a.level > 0) { before.current[a.bundle] = a.level; set(a, 0); } else set(a, before.current[a.bundle] ?? 1); }} className={`flex w-28 shrink-0 items-center gap-2 rounded text-left text-[12px] outline-none focus-visible:ring-2 focus-visible:ring-white/70 ${a.level === 0 ? "opacity-50" : ""}`}>
              {a.icon ? <img src={a.icon} alt="" width={20} height={20} className="size-5 shrink-0" /> : <span aria-hidden="true" className="size-5 shrink-0 rounded-md bg-white/20" />}
              <span className="truncate" translate="no">{a.name}</span>
            </button>
            <Slider label={`${a.name} volume`} value={a.level} max={2} step={0.05} mark={1} text={`${Math.round(a.level * 100)}%`} onChange={(v) => set(a, Math.abs(v - 1) < 0.06 ? 1 : v)} />
            <Percent v={a.level} />
          </li>
        ))}
        {apps?.length === 0 && <li className="px-1 text-xs text-neutral-400">Apps that play sound get their own slider here, up to 200%.</li>}
      </ul>
    </div>
  );
}
const Percent = ({ v }: { v: number }) => <span className="w-9 shrink-0 text-right font-mono text-[11px] tabular-nums">{Math.round(v * 100)}%</span>;

/** A short player for the tiles on the Info tab. */
export function PlayerTile({ open }: { open: boolean }) {
  const { np, send, setNp } = useNowPlaying(open);
  return (
    <div className="flex h-full items-center gap-2.5 px-3">
      {np?.art_url && <img src={np.art_url} alt="" width={36} height={36} className="size-9 shrink-0 rounded-lg object-cover" />}
      <div className="min-w-0 flex-1"><p className="truncate text-[13px] font-semibold">{np?.title ?? "Nothing is playing"}</p><p className="truncate text-[11px] text-neutral-300">{np?.artist}</p></div>
      {np && <Round label={np.playing ? "Pause" : "Play"} onClick={() => { setNp({ ...np, playing: !np.playing }); send("playpause"); }}><Glyph name={np.playing ? "pause" : "play"} size={18} /></Round>}
      {np && <Round label="Next track" onClick={() => send("next")}><Glyph name="next" /></Round>}
    </div>
  );
}
