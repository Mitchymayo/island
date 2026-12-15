/**
 * One session drawn as a small pixel office worker at a desk. Two frames per state, swapped by CSS in
 * hard steps, so a agency full of them costs next to nothing. Own artwork, greys only.
 */
import { memo } from "react";

export type State = "working" | "waiting" | "done" | "failed" | "stopped" | "resting";
/** x, y, width, height, shade. The grid is 26 by 20. */
type Px = [number, number, number, number, 0 | 1 | 2 | 3];

const shades = ["#ffffff", "#b4b4b8", "#77777c", "#141416"];

/** Eight hats, so sessions started together can be told apart. Each sits on row 5. */
const hats: Px[][] = [
  [[7, 3, 8, 2, 1], [9, 2, 4, 1, 1], [6, 5, 11, 1, 0]], // hard hat
  [[7, 2, 8, 3, 2], [14, 5, 5, 1, 2], [7, 4, 8, 1, 0]], // cap
  [[8, 0, 6, 4, 2], [8, 4, 6, 1, 0], [5, 5, 12, 1, 2]], // top hat
  [[7, 3, 8, 3, 1], [10, 1, 2, 2, 0], [7, 5, 8, 1, 2]], // bobble hat
  [[8, 4, 2, 2, 1], [12, 4, 2, 2, 1], [7, 2, 2, 2, 1], [13, 2, 2, 2, 1]], // horns
  [[10, 3, 2, 3, 2], [9, 1, 4, 2, 0]], // aerial
  [[8, 2, 6, 3, 1], [4, 5, 14, 1, 1], [8, 4, 6, 1, 3]], // wide brim
  [[7, 4, 2, 2, 0], [10, 3, 2, 3, 0], [13, 4, 2, 2, 0], [7, 5, 8, 1, 1]], // crown
];

const body: Px[] = [
  [6, 6, 10, 5, 0], // head
  [6, 11, 10, 4, 2], // vest
  [10, 11, 2, 4, 1], // zip
  [6, 15, 10, 1, 0],
  [7, 16, 3, 2, 0], [12, 16, 3, 2, 0], // legs
  [7, 18, 3, 1, 2], [12, 18, 3, 1, 2], // boots
];
const eyesOpen: Px[] = [[8, 8, 1, 2, 3], [13, 8, 1, 2, 3]];
const eyesShut: Px[] = [[8, 9, 2, 1, 3], [12, 9, 2, 1, 3]];
const armsDown: Px[] = [[4, 11, 2, 4, 0], [16, 11, 2, 4, 0]];
/** Desk, monitor and its dark screen. */
const desk: Px[] = [[17, 13, 9, 1, 1], [18, 14, 1, 5, 2], [24, 14, 1, 5, 2], [19, 6, 6, 5, 2], [20, 7, 4, 3, 3], [21, 11, 2, 2, 2]];
const lit: Px[] = [...desk, [20, 7, 4, 3, 0]];

const frames: Record<State, [Px[], Px[]]> = {
  // Typing, with lines running across the screen.
  working: [
    [...eyesOpen, ...desk, [4, 11, 2, 4, 0], [16, 11, 3, 2, 0], [20, 7, 3, 1, 0], [20, 9, 2, 1, 1]],
    [...eyesOpen, ...desk, [4, 11, 2, 4, 0], [16, 12, 3, 2, 0], [20, 7, 2, 1, 1], [20, 9, 4, 1, 0]],
  ],
  // Both arms up, waving.
  waiting: [
    [...eyesOpen, ...desk, [4, 7, 2, 5, 0], [2, 5, 2, 3, 0], [16, 7, 2, 5, 0], [17, 5, 2, 3, 0], [10, 10, 2, 1, 3]],
    [...eyesOpen, ...lit, [4, 6, 2, 6, 0], [4, 3, 2, 3, 0], [16, 6, 2, 6, 0], [16, 3, 2, 3, 0], [10, 10, 2, 1, 3]],
  ],
  // A tick on a bright screen.
  done: [
    [...eyesOpen, ...armsDown, [9, 10, 4, 1, 3], ...lit, [20, 8, 1, 1, 3], [21, 9, 1, 1, 3], [22, 8, 1, 1, 3], [23, 7, 1, 1, 3]],
    [...eyesShut, ...armsDown, [9, 10, 4, 1, 3], ...lit, [20, 8, 1, 1, 3], [21, 9, 1, 1, 3], [22, 8, 1, 1, 3], [23, 7, 1, 1, 3]],
  ],
  // A cross on the screen.
  failed: [
    [...eyesShut, ...armsDown, [10, 10, 2, 1, 3], ...desk, [20, 7, 1, 1, 0], [22, 7, 1, 1, 0], [21, 8, 1, 1, 0], [20, 9, 1, 1, 0], [22, 9, 1, 1, 0]],
    [...eyesShut, ...armsDown, [10, 10, 2, 1, 3], ...desk, [20, 7, 1, 1, 0], [22, 7, 1, 1, 0], [21, 8, 1, 1, 0], [20, 9, 1, 1, 0], [22, 9, 1, 1, 0]],
  ],
  // Screen off.
  stopped: [[...eyesShut, ...armsDown, ...desk], [...eyesShut, ...armsDown, ...desk]],
  // Asleep at the desk.
  resting: [
    [...eyesShut, ...armsDown, ...desk, [19, 2, 3, 1, 1], [20, 3, 1, 1, 1], [19, 4, 3, 1, 1]],
    [...eyesShut, ...armsDown, ...desk, [21, 0, 4, 1, 1], [23, 1, 1, 1, 1], [22, 2, 1, 1, 1], [21, 3, 4, 1, 1]],
  ],
};

function Frame({ px, name }: { px: Px[]; name: string }) {
  return <g className={name}>{px.map(([x, y, w, h, s], i) => <rect key={i} x={x} y={y} width={w} height={h} fill={shades[s]} />)}</g>;
}

export const PixelWorker = memo(function PixelWorker({ state, hat, scale = 4 }: { state: State; hat: number; scale?: number }) {
  return (
    <svg aria-hidden="true" width={26 * scale} height={20 * scale} viewBox="0 0 26 20" shapeRendering="crispEdges" className="pixel-worker" data-state={state} style={{ animationDelay: `${-(hat % 5) * 0.17}s` }}>
      <Frame px={body} name="body" />
      <Frame px={hats[hat % hats.length]} name="hat" />
      <Frame px={frames[state][0]} name="frame-a" />
      <Frame px={frames[state][1]} name="frame-b" />
    </svg>
  );
});
