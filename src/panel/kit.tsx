/** Small shared pieces for the panel's newer parts. */
import type { ReactNode } from "react";
import { call } from "../App";

/** Runs a command in the Swift part of the app. */
export const native = <T,>(name: string, args?: Record<string, unknown>, sample?: T) => call<T>("native", { name, args: args ?? {} }, sample);

export const field = "bg-white/[0.08] text-white ring-1 ring-white/[0.14] outline-none ring-inset placeholder:text-neutral-400 focus-visible:ring-2 focus-visible:ring-white/60";
export const row = "flex items-center gap-2.5 rounded-[12px] bg-white/[0.07] px-3 py-1 ring-1 ring-white/[0.12] ring-inset";

/** A native slider in the panel's own look, so the keyboard and VoiceOver work as usual. */
export function Slider({ label, value, min = 0, max = 1, step = 0.01, onChange, text, mark }: { label: string; value: number; min?: number; max?: number; step?: number; onChange: (v: number) => void; text?: string; mark?: number }) {
  return (
    <span className="relative flex min-w-0 flex-1 items-center">
      {mark != null && <span aria-hidden="true" className="absolute h-2.5 w-px bg-white/45" style={{ left: `calc(7px + (100% - 14px) * ${mark / max})` }} />}
      <input
        type="range" className="slider" aria-label={label} aria-valuetext={text} min={min} max={max} step={step} value={value}
        style={{ "--fill": `${((value - min) / (max - min)) * 100}%` } as React.CSSProperties}
        onChange={(e) => onChange(Number(e.target.value))}
      />
    </span>
  );
}

export function Round({ label, onClick, children, on, big }: { label: string; onClick: () => void; children: ReactNode; on?: boolean; big?: boolean }) {
  return (
    <button
      type="button" aria-label={label} title={label} aria-pressed={on} onClick={onClick}
      className={`flex shrink-0 items-center justify-center rounded-full outline-none transition-colors focus-visible:ring-2 focus-visible:ring-white/70 ${big ? "size-9" : "size-7"} ${on ? "bg-white text-black" : "text-white hover:bg-white/[0.16]"}`}
    >
      {children}
    </button>
  );
}

const paths = {
  play: "M7 4.5v15l12-7.5z", pause: "M7 5h3.5v14H7zM13.5 5H17v14h-3.5z",
  next: "M5 5v14l9-7zM15.5 5H18v14h-2.5z", previous: "M19 5v14l-9-7zM6 5h2.5v14H6z",
} as const;
const lines = {
  shuffle: "M3 7h3.5l9 10H20M3 17h3.5l2.6-2.9M13 9.6 15.5 7H20M17.5 4.5 20 7l-2.5 2.5M17.5 14.5 20 17l-2.5 2.5",
  repeat: "M5 11V9a3 3 0 0 1 3-3h10M15.5 3.5 18 6l-2.5 2.5M19 13v2a3 3 0 0 1-3 3H6M8.5 20.5 6 18l2.5-2.5",
  pin: "M9 4h6l-1 6 3 3H7l3-3zM12 13v7", cup: "M5 8h11v6a4 4 0 0 1-4 4H9a4 4 0 0 1-4-4zM16 9.5h1.5a2 2 0 0 1 0 5H16",
  mic: "M12 4a2.5 2.5 0 0 0-2.5 2.5v5a2.5 2.5 0 0 0 5 0v-5A2.5 2.5 0 0 0 12 4zM6.5 11.5a5.5 5.5 0 0 0 11 0M12 17v3",
} as const;
export function Glyph({ name, size = 16 }: { name: keyof typeof paths | keyof typeof lines; size?: number }) {
  const solid = name in paths;
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" aria-hidden="true" fill={solid ? "currentColor" : "none"} stroke={solid ? "none" : "currentColor"} strokeWidth={1.9} strokeLinecap="round" strokeLinejoin="round">
      <path d={solid ? paths[name as keyof typeof paths] : lines[name as keyof typeof lines]} />
    </svg>
  );
}
