// What the pointer does in the drawings when there is no other tool: it selects. The crosshair does the same from the keyboard.

import { INK } from "../colours.ts";
import { joined } from "../joined.ts";
import type { Box4 } from "../outline.ts";
import type { Pane, Pointer, Tool } from "../pane.ts";
import { at, blockAt, everything, inArea, type Ways } from "../pick.ts";
import { added, equal, toggled, withGroups } from "../select.ts";
import type { Point, Selection } from "../types.ts";
import { $ } from "./dom.ts";
import { hiddenOf } from "./layers.ts";
import { current } from "./layout.ts";
import { select, showSheet } from "./selection.ts";
import { canSelect, page, panes, shown } from "./shown.ts";

/** From where it began to where the pointer is. */
let box: { pane: Pane; from: Point; to: Point; drag: boolean } | null = null;
let crosshair: { pane: Pane; at: Point } | null = null;

const ways = (pane: Pane): Ways => ({ hidden: hiddenOf(pane.doc), flipped: pane === panes.board && shown.flipped, can: canSelect, single: page.canEdit });
/** A member of a group stands for all of it. The one alone comes by clicking again. */
const grouped = (pane: Pane, things: Selection): Selection => (page.canEdit ? withGroups(pane.doc!, things) : things);

export const showPoint = (at: Point | null) => void ($("#point").textContent = at ? `${at[0].toFixed(2)}, ${at[1].toFixed(2)} mm` : "");

/** From left to right it takes what is completely inside, and from right to left also what it touches. As seen. */
const touching = ({ pane, from, to }: { pane: Pane; from: Point; to: Point }) => (to[0] < from[0]) !== pane.view.flipped;

function takeBox(add: boolean): void {
  if (!box) return;
  const { pane, from, to } = box, area: Box4 = [Math.min(from[0], to[0]), Math.min(from[1], to[1]), Math.max(from[0], to[0]), Math.max(from[1], to[1])];
  const found = grouped(pane, inArea(pane.doc!, area, touching(box), ways(pane)));
  box = null;
  select(add ? added(shown.selection, found) : found, pane);
}

function dropBox(): boolean {
  const was = box;
  box = null;
  was?.pane.draw();
  return was !== null;
}

export function selecting(pane: Pane): Tool {
  let last: Point | null = null;
  return {
    click(p, double) {
      const doc = pane.doc!, { at: q, tolerance, shift } = p;
      if (crosshair && p !== keyed) hideCrosshair();
      if (box) {
        box.to = q;
        return takeBox(shift);
      }
      if (double) {
        const target = blockAt(doc, q)?.target, inside = shown.project?.sheets.find((s) => s.path === target);
        if (inside) showSheet(inside);
        return;
      }
      const found = at(doc, q, tolerance, ways(pane)).flatMap((s) => {
        const all = grouped(pane, [s]);
        return all.length > 1 ? [all, [s]] : [[s]];
      });
      if (shift) return found[0] && select(toggled(shown.selection, found[0]), pane);
      const again = last && Math.hypot(last[0] - q[0], last[1] - q[1]) < tolerance;
      const now = again ? found.findIndex((f) => equal(f, shown.selection)) : -1;
      last = q;
      select(found[(now + 1) % found.length] ?? [], pane);
    },
    hover(p) {
      showPoint(p?.at ?? null);
      if (!p || !box || box.drag || box.pane !== pane) return;
      box.to = p.at;
      pane.draw();
    },
    drag(from) {
      if (!page.canEdit) return null;
      hideCrosshair();
      const mine = (box = { pane, from: from.at, to: from.at, drag: true });
      return {
        move: ({ at }) => {
          mine.to = at;
          showPoint(at);
          pane.draw();
        },
        end: (p) => {
          mine.to = p.at;
          takeBox(p.shift);
        },
        cancel: dropBox,
      };
    },
    paint(ctx, pixel) {
      const ink = INK[page.theme];
      ctx.lineWidth = 1.25 * pixel;
      ctx.strokeStyle = ink.found;
      if (box?.pane === pane) {
        const { from, to } = box;
        ctx.fillStyle = ink.sheet;
        ctx.setLineDash(touching(box) ? [5 * pixel, 4 * pixel] : []);
        ctx.fillRect(from[0], from[1], to[0] - from[0], to[1] - from[1]);
        ctx.strokeRect(from[0], from[1], to[0] - from[0], to[1] - from[1]);
        ctx.setLineDash([]);
      }
      if (crosshair?.pane === pane) {
        const [x, y] = crosshair.at, r = 14 * pixel;
        ctx.beginPath();
        ctx.moveTo(x - r, y); ctx.lineTo(x + r, y);
        ctx.moveTo(x, y - r); ctx.lineTo(x, y + r);
        ctx.stroke();
      }
    },
  };
}
for (const pane of Object.values(panes)) pane.tool = selecting(pane);

/** In millimetres. The pins of a schematic are 1.27 apart. */
const STEP = { board: 0.5, schematic: 1.27 };

/** Moves the crosshair to the next place on the grid. It begins in the middle of what shows. */
export function step(right: number, down: number): void {
  const pane = current(), { doc } = pane, size = STEP[doc?.schematic ? "schematic" : "board"];
  if (!doc) return;
  const from = crosshair?.pane === pane ? crosshair.at : ([pane.view.x, pane.view.y] as Point), to = (v: number, by: number) => Math.round(v / size + by) * size;
  const first = crosshair?.pane !== pane;
  crosshair = { pane, at: first ? [to(from[0], 0), to(from[1], 0)] : [to(from[0], pane.view.flipped ? -right : right), to(from[1], down)] };
  if (box && !box.drag && box.pane === pane) box.to = crosshair.at;
  pane.follow(crosshair.at);
  showPoint(crosshair.at);
  pane.draw();
}

function hideCrosshair(): boolean {
  const was = crosshair;
  crosshair = null;
  was?.pane.draw();
  return was !== null;
}

let keyed: Pointer | null = null;
/** Clicks where the crosshair is. */
export function clickThere(shift: boolean): void {
  if (!crosshair?.pane.doc) return;
  const { pane, at } = crosshair;
  keyed = { at, tolerance: pane.tolerance, shift, free: false };
  pane.tool.click(keyed, false);
}

/** Begins a box at the crosshair. The next click ends it. */
export function startBox(): void {
  if (!page.canEdit) return;
  if (!crosshair) step(0, 0);
  if (crosshair) box = { pane: crosshair.pane, from: crosshair.at, to: crosshair.at, drag: false };
}

/** Goes back by one step: the box, what is selected, and then the crosshair. */
export function back(): void {
  if (Object.values(panes).some((p) => p.cancel()) || dropBox()) return;
  if (shown.selection.length) select([]);
  else hideCrosshair();
}

export function selectAll(): void {
  const pane = current();
  if (pane.doc) select(everything(pane.doc, ways(pane)), pane);
}

/** What is joined to the tracks or wires that are selected. */
export function selectJoined(): void {
  const pane = current();
  if (pane.doc && shown.selection.length) select(joined(pane.doc, shown.selection), pane);
}
