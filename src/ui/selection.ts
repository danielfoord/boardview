// Selecting on one drawing, and moving the others to it.

import type { Pane } from "../pane.ts";
import { at, blockAt } from "../pick.ts";
import type { Box, Doc, Item, Selection } from "../types.ts";
import { showDetail } from "./detail.ts";
import { $ } from "./dom.ts";
import { onJobviewChange } from "./jobview.ts";
import { isOn, layersOf, look } from "./layers.ts";
import { panes, sheet, shown } from "./shown.ts";

const has = (doc: Doc, s: Selection) => (s.type === "net" ? doc.nets.includes(s.key) : s.type === "ref" ? doc.parts.some((p) => p.ref === s.key) : false);

export const all = (s: Selection): Selection[] => [s, ...(s.also ?? [])];

function boxOf(doc: Doc, selected: Selection): Box | null {
  const keys = (type: Selection["type"]) => new Set(all(selected).filter((s) => s.type === type).map((s) => s.key));
  // A net can be all over the board. With a part, the part is where to look.
  const refs = keys("ref"), nets = keys("net"), boxes: Box[] = doc.parts.filter((p) => refs.has(p.ref));
  if (!boxes.length)
    for (const i of doc.items as Item[]) {
      if (!i.net || !nets.has(i.net) || i.zone) continue;
      for (const [x, y] of i.points ?? [[i.x, i.y]]) boxes.push({ x: x!, y: y!, w: 0, h: 0 });
    }
  if (!boxes.length) return null;
  const edge = (pick: (b: Box) => number, most: 1 | -1) => boxes.reduce((v, b) => (pick(b) * most > v * most ? pick(b) : v), -Infinity * most);
  const left = edge((b) => b.x - b.w / 2, -1), right = edge((b) => b.x + b.w / 2, 1), top = edge((b) => b.y - b.h / 2, -1), bottom = edge((b) => b.y + b.h / 2, 1);
  return { x: (left + right) / 2, y: (top + bottom) / 2, w: Math.max(right - left, 1), h: Math.max(bottom - top, 1) };
}

/** `from` is the drawing that was clicked. The others move to where it is. */
export function select(next: Selection | null, from?: Pane): void {
  shown.selection = next;
  if (next && next.type !== "sheet") {
    if (from !== panes.schematic && !(sheet() && has(sheet()!, next))) {
      const other = shown.project?.sheets.find((s) => has(s, next));
      if (other) showSheet(other);
    }
    for (const pane of Object.values(panes)) {
      const box = pane !== from && pane.doc && boxOf(pane.doc, next);
      if (box) pane.reveal(box);
    }
  }
  look();
  drawDetail();
}

for (const pane of Object.values(panes)) {
  let last: { x: number; y: number } | null = null;
  pane.onClick = (q, tolerance, double) => {
    const doc = pane.doc!;
    if (double) {
      const target = blockAt(doc, q)?.target, inside = shown.project?.sheets.find((s) => s.path === target);
      if (inside) showSheet(inside);
      return;
    }
    const found = at(doc, q, new Set(pane === panes.board ? layersOf(doc).filter((l) => !isOn(l)) : []), tolerance, shown.flipped);
    const again = last && Math.hypot(last.x - q[0], last.y - q[1]) < tolerance;
    const now = again ? found.findIndex((f) => f.type === shown.selection?.type && f.key === shown.selection.key) : -1;
    last = { x: q[0], y: q[1] };
    select(found[(now + 1) % found.length] ?? null, pane);
  };
  pane.onMove = (q) => {
    $("#point").textContent = q ? `${q[0].toFixed(2)}, ${q[1].toFixed(2)} mm` : "";
  };
}

export const drawDetail = () => showDetail({ select, showSheet });
onJobviewChange(drawDetail);

/** Remembers where a drawing is left. */
export function leave(pane: Pane): void {
  if (!pane.doc) return;
  if (pane.isFitted) shown.views.delete(pane.doc.path);
  else shown.views.set(pane.doc.path, pane.view);
}

/** Shows a drawing where it was left. The one that shows already, read again, stays where it is. */
export function put(pane: Pane, next: Doc | null): void {
  const same = next !== null && pane.doc?.path === next.path;
  pane.show(next, same);
  const view = next && !same && shown.views.get(next.path);
  if (view) pane.restore(view);
  if (pane !== panes.schematic) return;
  shown.sheet = next?.path ?? "";
  for (const b of document.querySelectorAll<HTMLElement>("#sheets button")) b.toggleAttribute("aria-current", b.dataset.sheet === shown.sheet);
}

export function showSheet(next: Doc): void {
  leave(panes.schematic);
  if (shown.selection?.type === "sheet") select(null);
  put(panes.schematic, next);
}
