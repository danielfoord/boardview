// Measures between two points.

import { INK } from "../colours.ts";
import type { Pane, Pointer, Tool } from "../pane.ts";
import type { Doc } from "../types.ts";
import { between } from "../units.ts";
import { measure, showPoint } from "./grid.ts";
import { page, panes } from "./shown.ts";
import { caption, mark, snapped } from "./snap.ts";
import type { Snapped } from "../snap.ts";

/** `done` once the second point is set. It stays until the next one begins. */
let line: { pane: Pane; doc: Doc; from: Snapped; to: Snapped; done: boolean } | null = null;
let pointer: { pane: Pane; at: Snapped } | null = null;

export function measuring(pane: Pane): Tool {
  const start = (p: Pointer) => {
    const from = snapped(pane, p);
    line = { pane, doc: pane.doc!, from, to: from, done: false };
  };
  const follow = (p: Pointer | null) => {
    pointer = p && { pane, at: snapped(pane, p) };
    if (pointer && line?.pane === pane && !line.done) line.to = pointer.at;
    showPoint(pointer?.at.at ?? null, pointer && line?.pane === pane && !line.done ? line.from.at : null);
    for (const other of Object.values(panes)) other.draw();
  };
  const finish = (p: Pointer) => {
    follow(p);
    if (line) line.done = true;
  };
  return {
    click(p, double) {
      if (double) return;
      if (line?.pane === pane && line.doc === pane.doc && !line.done) finish(p);
      else start(p), follow(p);
    },
    hover: follow,
    drag(from) {
      start(from);
      return { move: follow, end: finish, cancel: () => void clear() };
    },
    cancel: clear,
    paint(ctx, pixel) {
      const ink = INK[page.theme].tool;
      if (line?.pane === pane && line.doc === pane.doc) {
        const [a, b] = [line.from.at, line.to.at], far = Math.hypot(b[0] - a[0], b[1] - a[1]), [u, v] = far ? [(b[1] - a[1]) / far, (a[0] - b[0]) / far] : [0, 0], end = 7 * pixel;
        ctx.strokeStyle = ink;
        ctx.lineWidth = 1.5 * pixel;
        ctx.beginPath();
        ctx.moveTo(...a); ctx.lineTo(...b);
        for (const [x, y] of [a, b]) ctx.moveTo(x - u * end, y - v * end), ctx.lineTo(x + u * end, y + v * end);
        ctx.stroke();
        caption(ctx, pixel, b, between(a, b, measure.unit), pane.view.flipped);
      }
      if (pointer?.pane === pane) mark(ctx, pixel, pointer.at);
    },
  };
}

/** Takes the line away. Whether there was one. */
function clear(): boolean {
  const was = line;
  line = null;
  was?.pane.draw();
  return was !== null;
}
export function stopMeasuring(): void {
  clear();
  pointer = null;
}
