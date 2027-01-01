// What is moved or pasted in the window: it gives ../mover.ts what that needs of the page, and draws it.

import { INK } from "../colours.ts";
import { type Desk, Mover } from "../mover.ts";
import type { Pane } from "../pane.ts";
import { Loose } from "../scene.ts";
import { begin as doing } from "./doing.ts";
import { act, onOtherEdit } from "./edit.ts";
import { gridOf, showPoint } from "./grid.ts";
import { hiddenOf } from "./layers.ts";
import { current } from "./layout.ts";
import { notice } from "./notice.ts";
import { onPlaceChange } from "./place.ts";
import { select } from "./selection.ts";
import { page, shown, type Tab } from "./shown.ts";
import { caption, mark } from "./snap.ts";
import { warn } from "./wiring.ts";

let onPasting: Desk<Tab, Pane>["pasting"] = () => {};
/** Called when something is taken up or let go that is to be pasted. */
export const onPastingChange = (then: typeof onPasting): void => void (onPasting = then);

export const mover = new Mover<Tab, Pane>({
  front: () => shown,
  selected: () => ({ pane: shown.selectedIn ?? current(), selection: shown.selection }),
  select,
  canEdit: () => page.canEdit,
  isOld: () => shown.mine !== null,
  grid: gridOf,
  hidden: hiddenOf,
  act,
  notice,
  doing,
  carries: (on) => void document.body.classList.toggle("carries", on),
  point: showPoint,
  pasting: (...what) => onPasting(...what),
});
onOtherEdit(() => mover.settle());
onPlaceChange((...all) => void mover.putAt(...all));

export function paint(pane: Pane, ctx: CanvasRenderingContext2D, pixel: number): void {
  const m = mover.picture(pane);
  if (!m) return;
  const ink = INK[page.theme], colour = m.clash.length ? ink.onlyHere : ink.found, scale = Math.hypot(ctx.getTransform().a, ctx.getTransform().b), way = { scale, pixel: pixel * scale, hidden: hiddenOf(m.doc), theme: page.theme };
  for (const l of m.loose) l.paint(ctx, m.by, way);
  if (m.followed) {
    const { lines, added, junctions, shifted } = m.followed;
    ctx.strokeStyle = ctx.fillStyle = colour;
    ctx.lineCap = "round";
    for (const [bus, all] of [[false, [...lines.filter((l) => l.from.kind !== "bus"), ...added.filter((l) => !l.bus)]], [true, [...lines.filter((l) => l.from.kind === "bus"), ...added.filter((l) => l.bus)]]] as const) {
      ctx.lineWidth = Math.max(bus ? 0.3 : 0.15, 2 * pixel);
      ctx.beginPath();
      for (const { ends: [a, b] } of all) ctx.moveTo(...a), ctx.lineTo(...b);
      ctx.stroke();
    }
    for (const [x, y] of junctions) ctx.beginPath(), ctx.arc(x, y, 0.45, 0, 2 * Math.PI), ctx.fill();
    for (const { from, by } of shifted) new Loose(m.doc, [from], [], pane.view.flipped).paint(ctx, by, way);
  }
  // The pins that are connected where it is now.
  const r = Math.max(0.55, 4 * pixel);
  ctx.strokeStyle = colour;
  ctx.lineWidth = Math.max(0.2, 2 * pixel);
  for (const [x, y] of m.touching) ctx.beginPath(), ctx.arc(x, y, r, 0, 2 * Math.PI), ctx.stroke();
  if (m.to) mark(ctx, pixel, m.to);
  if (m.clash.length) caption(ctx, pixel, m.to?.at ?? [m.grip[0] + m.by[0], m.grip[1] + m.by[1]], warn(m.clash), pane.view.flipped, colour);
}
