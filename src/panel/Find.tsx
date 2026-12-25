/** Search over everything in Island: tabs, tiles, tools and settings. */
import { useEffect, useRef, useState } from "react";
import { Pill, type Grow } from "../App";
import { settings } from "../Settings";
import { field } from "./kit";
import { catalog, type Setup, type Tab, type TileId } from "./layout";

export type FindActs = { tab: (t: Tab) => void; tool: (t: TileId) => void; add: (t: TileId) => void; remove: (t: TileId) => void; settings: (page: string) => void };
type Hit = { key: string; name: string; kind: string; go: () => void; tile?: TileId };

export function Find({ open, grow, setup, tabs, acts }: { open: boolean; grow: Grow; setup: Setup; tabs: { value: Tab; label: string }[]; acts: FindActs }) {
  const [q, setQ] = useState("");
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => input.current?.focus(), []);
  useEffect(() => { if (!open) return; grow(130, "find"); return () => grow(0, "find"); }, [open, grow]);
  const all: Hit[] = [
    ...tabs.map((t) => ({ key: `tab-${t.value}`, name: t.label, kind: "Tab", go: () => acts.tab(t.value) })),
    ...(Object.keys(catalog) as TileId[]).map((t) => ({ key: `tile-${t}`, name: catalog[t].name, kind: "tool" in catalog[t] || t === "awake" ? "Tool" : "Tile", tile: t, go: () => acts.tool(t) })),
    ...settings.flatMap((p) => p.items.map((i) => ({ key: `set-${i.key}`, name: i.name, kind: "Setting", go: () => acts.settings(p.id) }))),
  ];
  const find = q.trim().toLowerCase();
  const hits = all.filter((h) => `${h.name} ${h.kind}`.toLowerCase().includes(find)).slice(0, 40);
  return (
    <div className="flex min-h-0 flex-1 flex-col gap-2 px-1">
      <input
        ref={input} type="search" name="find" aria-label="Search everything in Island" placeholder="Find a tool, tile or setting…" autoComplete="off" spellCheck={false}
        value={q} onChange={(e) => setQ(e.target.value)} onKeyDown={(e) => { if (e.key === "Enter" && find) hits[0]?.go(); }}
        className={`h-8 w-full shrink-0 rounded-full px-3.5 text-[13px] ${field}`}
      />
      <ul className="flex min-h-0 flex-1 flex-col gap-1 overflow-y-auto overscroll-contain" aria-label="Results">
        {!hits.length && <li className="px-1 py-2 text-[12px] text-neutral-300">No match. Try “lyrics” or “timer”.</li>}
        {hits.map((h) => (
          <li key={h.key} className="flex items-center gap-1.5 rounded-[12px] bg-white/[0.07] pr-1 ring-1 ring-white/[0.12] ring-inset">
            <button type="button" onClick={h.go} className="flex h-9 min-w-0 flex-1 items-center gap-2 rounded-[12px] px-3 text-left text-[12px] outline-none hover:bg-white/[0.1] focus-visible:ring-2 focus-visible:ring-white/70">
              <span className="min-w-0 flex-1 truncate">{h.name}</span><span className="shrink-0 text-[11px] text-neutral-300">{h.kind}</span>
            </button>
            {h.tile && (setup.home.some((x) => x.id === h.tile)
              ? <Pill label={`Remove ${h.name} from Home`} onClick={() => acts.remove(h.tile!)}>Remove</Pill>
              : <Pill label={`Add ${h.name} to Home`} onClick={() => acts.add(h.tile!)}>Add</Pill>)}
          </li>
        ))}
      </ul>
    </div>
  );
}
