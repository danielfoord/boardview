// The grid, and the places that the pointer is drawn to.
import type { Doc, Item, Piece, Point } from "./types.ts";
import { Where } from "./where.ts";

export type Kind = "board" | "schematic";
type Size = readonly [size: number, unit: "mm" | "mil"];

/** From coarse to fine. */
export const SIZES: Record<Kind, readonly Size[]> = {
  board: [[5, "mm"], [2.5, "mm"], [1, "mm"], [0.5, "mm"], [0.25, "mm"], [0.1, "mm"], [0.05, "mm"], [0.01, "mm"], [100, "mil"], [50, "mil"], [25, "mil"], [10, "mil"], [5, "mil"], [1, "mil"]],
  // The pins of KiCad's symbols are 50 mil apart.
  schematic: [[100, "mil"], [50, "mil"], [25, "mil"], [10, "mil"]],
};
export const USUAL: Record<Kind, number> = { board: 3, schematic: 1 };
export const inMillimetres = ([size, unit]: Size) => (unit === "mm" ? size : size * 0.0254);

export interface Grid {
  size: number;
  origin: Point;
}

/** KiCad keeps six decimals. */
const tidy = (v: number) => Math.round(v * 1e6) / 1e6;
export const onGrid = ([x, y]: Point, { size, origin: [u, v] }: Grid): Point => [tidy(u + Math.round((x - u) / size) * size), tidy(v + Math.round((y - v) / size) * size)];

/** How far apart the dots are that show it: as far as the grid, or a round multiple if they would be too close to tell apart. */
export function spacing(size: number, least: number): number {
  for (let by = 1; ; by *= 10) for (const n of [1, 2, 5]) if (size * by * n >= least) return size * by * n;
}

/** A place on a thing that others are put on. */
export interface Anchor {
  at: Point;
  from: Piece;
}

const middle = (a: Point, b: Point): Point => [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2];

/** Pads, pins, and the ends, corners, middles and centres of lines. */
function places(i: Item, schematic: boolean): Point[] {
  if (i.joint) return [i.joint];
  if (i.w || i.noConnect || i.picture) return [[i.x, i.y]];
  const { points } = i;
  // The lines of a symbol and of a label only show what it is.
  if (!points || i.zone || (schematic && !/^(Wires|Buses|Drawings|Sheets)$/.test(i.layer))) return [];
  const ends = [points[0]!, points.at(-1)!];
  if (i.smooth) return [...ends, points[Math.floor(points.length / 2)]!, ...(i.centre ? [i.centre] : [])];
  return [...points, ...points.slice(1).map((p, n) => middle(points[n]!, p))];
}

const anchors = new Where<Anchor & { item: Item | null }>(function* (from, { schematic }) {
  if (from.at) yield [[...from.at, ...from.at], { at: from.at, from, item: null }];
  for (const item of from.items) for (const at of places(item, schematic)) yield [[...at, ...at], { at, from, item }];
});

/** On a large board that takes a moment the first time. */
export const readyToSnap = (doc: Doc): void => void anchors.in(doc);

/** The closest one that isn't farther than `reach`. Things that are being moved are passed over. */
export function anchorAt(doc: Doc, [x, y]: Point, reach: number, can: (i: Item | null, from: Piece) => boolean = () => true): Anchor | null {
  let best: Anchor | null = null, least = reach;
  for (const a of anchors.in(doc).near.at([x - reach, y - reach, x + reach, y + reach])) {
    const far = Math.hypot(a.at[0] - x, a.at[1] - y);
    if (far < least && can(a.item, a.from)) [best, least] = [{ at: [tidy(a.at[0]), tidy(a.at[1])], from: a.from }, far];
  }
  return best;
}
