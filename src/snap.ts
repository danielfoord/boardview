// Where a pointer comes to rest: on a pad, a pin, an end, a middle or a centre that is close, and else on the grid.
import { type Anchor, anchorAt, type Grid, onGrid } from "./grid.ts";
import type { Pointer } from "./pane.ts";
import { shown as seen } from "./pick.ts";
import type { Doc, Piece, Point } from "./types.ts";

export interface Snapped {
  at: Point;
  /** What it is on. Null for the grid, and with ⌘ or Ctrl held for nothing. */
  on: Anchor | null;
}

/** What is on a layer that is hidden doesn't count, and neither does what `can` passes over. */
export function snapped(doc: Doc, { at, reach, free }: Pick<Pointer, "at" | "reach" | "free">, grid: Grid, hidden: ReadonlySet<string>, can: (p: Piece) => boolean = () => true): Snapped {
  if (free) return { at, on: null };
  const on = anchorAt(doc, at, reach, (i, from) => (!i || seen(i, hidden)) && can(from));
  return { at: on?.at ?? onGrid(at, grid), on };
}
