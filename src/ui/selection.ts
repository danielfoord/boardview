// What is selected, in both drawings, and which sheet shows.

import type { Pane } from "../pane.ts";
import { outlines, reach } from "../outline.ts";
import { piecesOf } from "../select.ts";
import type { Box, Doc, Selected, Selection } from "../types.ts";
import { showDetail } from "./detail.ts";
import { onJobviewChange } from "./jobview.ts";
import { look } from "./layers.ts";
import { panes, sheet, shown } from "./shown.ts";

const isIn = (doc: Doc, s: Selected) => (s.type === "net" ? doc.nets.includes(s.key) : s.type === "ref" ? doc.parts.some((p) => p.ref === s.key) : doc.pieces.has(s.key));

/** Where to look for what is selected. */
function boxOf(doc: Doc, selection: Selection): Box | null {
  const keys = (type: Selected["type"]) => new Set(selection.filter((s) => s.type === type).map((s) => s.key));
  // A net can be all over the board. With a part, the part is where to look.
  const refs = keys("ref"), nets = keys("net"), boxes: Box[] = doc.parts.filter((p) => refs.has(p.ref));
  for (const p of piecesOf(doc, selection.filter((s) => s.type === "item"))) {
    const [left, top, right, bottom] = reach(p.items.flatMap(outlines));
    boxes.push({ x: (left + right) / 2, y: (top + bottom) / 2, w: right - left, h: bottom - top });
  }
  if (!boxes.length)
    for (const i of doc.items) {
      if (!i.net || !nets.has(i.net) || i.zone) continue;
      for (const [x, y] of i.points ?? [[i.x, i.y]]) boxes.push({ x: x!, y: y!, w: 0, h: 0 });
    }
  if (!boxes.length) return null;
  const edge = (pick: (b: Box) => number, most: 1 | -1) => boxes.reduce((v, b) => (pick(b) * most > v * most ? pick(b) : v), -Infinity * most);
  const left = edge((b) => b.x - b.w / 2, -1), right = edge((b) => b.x + b.w / 2, 1), top = edge((b) => b.y - b.h / 2, -1), bottom = edge((b) => b.y + b.h / 2, 1);
  return { x: (left + right) / 2, y: (top + bottom) / 2, w: Math.max(right - left, 1), h: Math.max(bottom - top, 1) };
}

/** `from` is the drawing that it was selected in. The others move to where it is. */
export function select(next: Selection, from?: Pane): void {
  shown.selection = next;
  shown.selectedIn = from ?? null;
  // Things without a name are in one drawing only.
  const named = next.filter((s) => s.type !== "item");
  if (next.length && (!from || named.length)) {
    const wanted = from ? named : next;
    if (from !== panes.schematic && !(sheet() && wanted.some((s) => isIn(sheet()!, s)))) {
      const other = shown.project?.sheets.find((s) => wanted.some((w) => isIn(s, w)));
      if (other) showSheet(other);
    }
    for (const pane of Object.values(panes)) {
      const box = pane !== from && pane.doc && boxOf(pane.doc, wanted);
      if (box) pane.reveal(box);
    }
  }
  look();
  drawDetail();
}

const followers: (() => void)[] = [];
/** Called when something else is selected, and when what there is to say about it has changed. */
export const onDetail = (follow: () => void): void => void followers.push(follow);
export function drawDetail(): void {
  showDetail({ select, showSheet });
  for (const f of followers) f();
}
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
  const before = sheet();
  put(panes.schematic, next);
  // What has no name stays behind on its sheet.
  const named = shown.selection.filter((s) => s.type !== "item" || !before?.pieces.has(s.key) || next.pieces.has(s.key));
  if (named.length === shown.selection.length) return;
  shown.selection = named;
  look();
  drawDetail();
}
