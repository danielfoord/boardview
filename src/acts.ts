// What the app is asked to do with the things in a file.
import type { Changes } from "./follow.ts";
import { type Step, tidy } from "./steps.ts";
import type { Piece, Point } from "./types.ts";

/** As the library in Rust has them. */
export type Act =
  | { place: { ids: string[]; steps: Step[] } }
  | { points: { id: string; points: readonly Point[] } }
  | { width: { ids: string[]; width: number } }
  | { remove: { ids: string[] } }
  /** Each as KiCad's text. */
  | { add: { pieces: string[] } }
  /** What the app has made of the clipboard. */
  | { paste: { text: string; steps: Step[] } };

const ids = (pieces: Iterable<Piece>) => [...pieces].map((p) => p.id);
const id = () => `(uuid "${crypto.randomUUID()}")`;
const at = (p: Point) => p.map(tidy).join(" ");

export const wire = ([a, b]: readonly [Point, Point], bus: boolean) => `(${bus ? "bus" : "wire"} (pts (xy ${at(a)}) (xy ${at(b)})) (stroke (width 0) (type default)) ${id()})`;
/** From a bus to a wire, always as large as KiCad's. */
export const entry = (p: Point, size: Point = [2.54, 2.54]) => `(bus_entry (at ${at(p)}) (size ${at(size)}) (stroke (width 0) (type default)) ${id()})`;
export const junction = (p: Point) => `(junction (at ${at(p)}) (diameter 0) (color 0 0 0 0) ${id()})`;

export const cross = (p: Point) => `(no_connect (at ${at(p)}) ${id()})`;

/** Puts things somewhere else, with all that follows from it. */
export function placing({ moved, shifted, lines, removed, added, junctions }: Changes, steps: Step[]): Act[] {
  const acts: Act[] = moved.size ? [{ place: { ids: ids(moved), steps } }] : [];
  for (const { from, by } of shifted) acts.push({ place: { ids: [from.id], steps: [{ move: by }] } });
  for (const { from, ends } of lines) acts.push({ points: { id: from.id, points: ends } });
  if (removed.length) acts.push({ remove: { ids: ids(removed) } });
  const pieces = [...added.map((l) => wire(l.ends, l.bus)), ...junctions.map(junction)];
  if (pieces.length) acts.push({ add: { pieces } });
  return acts;
}

export const removing = (pieces: Iterable<Piece>): Act[] => [{ remove: { ids: ids(pieces) } }];
