// The tools for wires, buses and no-connect marks: they give ../drawer.ts what that needs of the page, and draw it.

import { INK } from "../colours.ts";
import { Drawer } from "../drawer.ts";
import type { Pane, Tool } from "../pane.ts";
import { act } from "./edit.ts";
import { gridOf, showPoint } from "./grid.ts";
import { hiddenOf } from "./layers.ts";
import { current } from "./layout.ts";
import { notice } from "./notice.ts";
import { page, shown, type Tab } from "./shown.ts";
import { caption, mark } from "./snap.ts";

export const drawer = new Drawer<Tab, Pane>({
  front: () => shown,
  selected: () => ({ pane: shown.selectedIn ?? current(), selection: shown.selection }),
  canEdit: () => page.canEdit,
  isOld: () => shown.mine !== null,
  grid: gridOf,
  hidden: hiddenOf,
  act,
  notice,
  point: showPoint,
});

/** Says that two nets with names become one. */
export const warn = (names: readonly string[]): string => `This connects ${names.join(" and ")}`;

export const wiring = (pane: Pane): Tool => ({
  click: (p, double) => void drawer.click(pane, p, double),
  hover: (p) => drawer.hover(pane, p),
  drag: (from) => drawer.dragging(pane, from),
  cancel: () => drawer.drop(),
  paint(ctx, pixel) {
    const sketch = drawer.sketch(pane);
    if (!sketch) return;
    const { way, to, dots, clash } = sketch, ink = INK[page.theme];
    ctx.strokeStyle = ctx.fillStyle = clash.length ? ink.onlyHere : ink.found;
    ctx.lineWidth = drawer.bus ? Math.max(0.3, 4 * pixel) : Math.max(0.15, 2 * pixel);
    ctx.lineCap = ctx.lineJoin = "round";
    ctx.beginPath();
    way.forEach((p, n) => (n ? ctx.lineTo(...p) : ctx.moveTo(...p)));
    ctx.stroke();
    for (const [x, y] of dots) ctx.beginPath(), ctx.arc(x, y, 0.45, 0, 2 * Math.PI), ctx.fill();
    mark(ctx, pixel, to);
    if (clash.length) caption(ctx, pixel, to.at, warn(clash), false, ink.onlyHere);
  },
});

/** Half of how wide the mark is, as KiCad draws it. */
const ARM = 0.635;
export const marking = (pane: Pane): Tool => ({
  click: (p, double) => void (double || drawer.mark(pane, p)),
  hover: (p) => drawer.hover(pane, p),
  paint(ctx, pixel) {
    const to = drawer.sketch(pane)?.to;
    if (!to) return;
    const [x, y] = to.at;
    ctx.strokeStyle = INK[page.theme].found;
    ctx.lineWidth = Math.max(0.15, 2 * pixel);
    ctx.beginPath();
    ctx.moveTo(x - ARM, y - ARM); ctx.lineTo(x + ARM, y + ARM);
    ctx.moveTo(x - ARM, y + ARM); ctx.lineTo(x + ARM, y - ARM);
    ctx.stroke();
    // The cross of the grid would only blot it.
    if (to.on) mark(ctx, pixel, to);
  },
});
