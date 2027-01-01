// The pointer of the keyboard: the arrow keys move it along the grid, and Enter clicks where it is.

import { INK } from "../colours.ts";
import { onGrid } from "../grid.ts";
import type { Pane, Pointer } from "../pane.ts";
import type { Point } from "../types.ts";
import { $ } from "./dom.ts";
import { gridOf } from "./grid.ts";
import { current } from "./layout.ts";
import { page } from "./shown.ts";

let crosshair: { pane: Pane; at: Point } | null = null;

/** It goes to what is less than half a step away: farther, and the next step couldn't leave it. */
const pointer = ({ pane, at }: { pane: Pane; at: Point }, shift = false): Pointer => ({ at, tolerance: pane.tolerance, reach: gridOf(pane.doc!).size / 2, shift, free: false });

/** Moves it by so many steps. It begins in the middle of what shows. */
export function step(right: number, down: number): { pane: Pane; at: Point } | null {
  const pane = current(), { doc, view } = pane;
  if (!doc) return null;
  const grid = gridOf(doc), there = crosshair?.pane === pane ? crosshair.at : null;
  const [x, y] = onGrid(there ?? [view.x, view.y], grid), by = there ? grid.size : 0;
  hide();
  crosshair = { pane, at: onGrid([x + (view.flipped ? -right : right) * by, y + down * by], grid) };
  pane.follow(crosshair.at);
  pane.tool.hover?.(pointer(crosshair));
  pane.draw();
  return crosshair;
}

export const there = () => crosshair;
/** The same as a pointer, in the drawing it is in. */
export const pointerThere = (pane: Pane): Pointer | null => (crosshair?.pane === pane ? pointer(crosshair) : null);

/** Whether it showed. */
export function hide(): boolean {
  const was = crosshair;
  crosshair = null;
  was?.pane.draw();
  return was !== null;
}
for (const id of ["#board", "#schematic"]) $(id).addEventListener("pointerdown", hide);

export function clickThere(shift: boolean): void {
  if (crosshair?.pane.doc) crosshair.pane.tool.click(pointer(crosshair, shift), false);
}

export function paint(pane: Pane, ctx: CanvasRenderingContext2D, pixel: number): void {
  if (crosshair?.pane !== pane) return;
  const [x, y] = crosshair.at, r = 14 * pixel;
  ctx.strokeStyle = INK[page.theme].found;
  ctx.lineWidth = 1.25 * pixel;
  ctx.beginPath();
  ctx.moveTo(x - r, y); ctx.lineTo(x + r, y);
  ctx.moveTo(x, y - r); ctx.lineTo(x, y + r);
  ctx.stroke();
}
