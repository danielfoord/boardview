// Draws the pointer to pads, pins, ends, middles and centres, and else to the grid.

import { INK } from "../colours.ts";
import { type Anchor, anchorAt, onGrid } from "../grid.ts";
import type { Pane, Pointer } from "../pane.ts";
import { shown as seen } from "../pick.ts";
import type { Piece, Point } from "../types.ts";
import { gridOf } from "./grid.ts";
import { hiddenOf } from "./layers.ts";
import { page } from "./shown.ts";

export interface Snapped {
  at: Point;
  /** What it is on. Null for the grid, and with ⌘ or Ctrl held for nothing. */
  on: Anchor | null;
}

export function snapped(pane: Pane, { at, reach, free }: Pointer, can: (p: Piece) => boolean = () => true): Snapped {
  if (free) return { at, on: null };
  const doc = pane.doc!, hidden = hiddenOf(doc);
  const on = anchorAt(doc, at, reach, (i, from) => (!i || seen(i, hidden)) && can(from));
  return { at: on?.at ?? onGrid(at, gridOf(doc)), on };
}

/** A ring where there is a thing, and a small cross on the grid. */
export function mark(ctx: CanvasRenderingContext2D, pixel: number, { at: [x, y], on }: Snapped): void {
  const r = (on ? 6 : 4) * pixel;
  ctx.strokeStyle = INK[page.theme].tool;
  ctx.lineWidth = 1.5 * pixel;
  ctx.beginPath();
  if (on) ctx.arc(x, y, r, 0, 2 * Math.PI);
  else {
    ctx.moveTo(x - r, y); ctx.lineTo(x + r, y);
    ctx.moveTo(x, y - r); ctx.lineTo(x, y + r);
  }
  ctx.stroke();
}

/** Text beside a point, the right way around also on the back of a board. */
export function caption(ctx: CanvasRenderingContext2D, pixel: number, [x, y]: Point, text: string, flipped: boolean): void {
  const ink = INK[page.theme];
  ctx.save();
  ctx.translate(x, y);
  ctx.scale(flipped ? -pixel : pixel, pixel);
  ctx.font = "600 12px -apple-system, BlinkMacSystemFont, 'Segoe UI', system-ui, sans-serif";
  ctx.textAlign = "left";
  ctx.textBaseline = "middle";
  const wide = ctx.measureText(text).width + 14, high = 22, gap = 12;
  // On the other side of the point where it wouldn't fit.
  const { a, d, e, f } = ctx.getTransform(), { width, height } = ctx.canvas;
  const left = e + (gap + wide) * a > width ? -gap - wide : gap, top = f + (gap + high) * d > height ? -gap - high : gap;
  ctx.fillStyle = ink.back;
  ctx.strokeStyle = ink.tool;
  ctx.lineWidth = 1;
  ctx.beginPath();
  ctx.roundRect(left, top, wide, high, 5);
  ctx.fill();
  ctx.stroke();
  ctx.fillStyle = ink.tool;
  ctx.fillText(text, left + 7, top + high / 2 + 0.5);
  ctx.restore();
}
