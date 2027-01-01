// What the pointer does in the drawings when there is no other tool: it selects.

import { INK } from "../colours.ts";
import { joined } from "../joined.ts";
import type { Box4 } from "../outline.ts";
import type { Drag, Pane, Pointer, Tool } from "../pane.ts";
import { at, blockAt, everything, inArea, type Ways } from "../pick.ts";
import { added, equal, piecesOf, thing, toggled, withGroups } from "../select.ts";
import type { Point, Selection } from "../types.ts";
import { step, there } from "./crosshair.ts";
import { begin } from "./doing.ts";
import { showPoint } from "./grid.ts";
import { hiddenOf } from "./layers.ts";
import { current } from "./layout.ts";
import { mover, paint } from "./mover.ts";
import { select, showSheet } from "./selection.ts";
import { canSelect, page, panes, shown } from "./shown.ts";

/** From where it began to where the pointer is. */
let box: { pane: Pane; from: Point; to: Point; drag: boolean } | null = null;

const ways = (pane: Pane): Ways => ({ hidden: hiddenOf(pane.doc), flipped: pane === panes.board && shown.flipped, can: canSelect, single: page.canEdit });
/** A member of a group stands for all of it. The one alone comes by clicking again. */
const grouped = (pane: Pane, things: Selection): Selection => (page.canEdit ? withGroups(pane.doc!, things) : things);

/** From left to right it takes what is completely inside, and from right to left also what it touches. As seen. */
const touching = ({ pane, from, to }: { pane: Pane; from: Point; to: Point }) => (to[0] < from[0]) !== pane.view.flipped;

function takeBox(add: boolean): void {
  if (!box) return;
  const { pane, from, to } = box, area: Box4 = [Math.min(from[0], to[0]), Math.min(from[1], to[1]), Math.max(from[0], to[0]), Math.max(from[1], to[1])];
  const found = grouped(pane, inArea(pane.doc!, area, touching(box), ways(pane)));
  dropBox();
  select(add ? added(shown.selection, found) : found, pane);
}

function dropBox(): boolean {
  const was = box;
  box = null;
  if (was) begin();
  was?.pane.draw();
  return was !== null;
}

/** What a drag moves on a board without being selected first. Nobody means to take hold of a zone, or of the edge. */
const LOOSE = /^(footprint|module|gr_text|gr_text_box|dimension|image|table)$/;

/** Takes hold of a corner of a wire, or else of what is under the pointer. */
function grab(pane: Pane, from: Pointer): Drag | null {
  const doc = pane.doc!, chosen = new Set(piecesOf(doc, shown.selection));
  const under = at(doc, from.at, from.tolerance, ways(pane)).filter((s) => s.type !== "net"), [first] = under, [piece] = first ? piecesOf(doc, [first]) : [];
  const corner = mover.draggingCorner(pane, from, piece);
  if (corner) return corner;
  if (under.some((s) => piecesOf(doc, [s]).some((p) => chosen.has(p)))) {
    if (shown.selectedIn !== pane) select([...chosen].map(thing), pane);
  } else {
    if (!piece || !(doc.schematic || LOOSE.test(piece.kind))) return null;
    select(grouped(pane, [first!]), pane);
  }
  return mover.dragging(pane, piecesOf(doc, shown.selection), from);
}

export function selecting(pane: Pane): Tool {
  let last: Point | null = null;
  return {
    click(p, double) {
      const doc = pane.doc!, { at: q, tolerance, shift } = p;
      if (mover.holds(pane)) return mover.putDown(pane, p);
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
      if (mover.holds(pane)) return mover.carryTo(pane, p);
      showPoint(p?.at ?? null, p && box?.pane === pane ? box.from : null);
      if (!p || !box || box.drag || box.pane !== pane) return;
      box.to = p.at;
      pane.draw();
    },
    drag(from) {
      if (!page.canEdit) return null;
      if (mover.holds(pane)) return { move: (p) => mover.carryTo(pane, p), end: (p) => mover.putDown(pane, p), cancel: () => void mover.letGo() };
      const held = from.shift ? null : grab(pane, from);
      if (held) return held;
      const mine = (box = { pane, from: from.at, to: from.at, drag: true });
      begin("Select in a Box", "Let go to select what is in it");
      return {
        move: ({ at }) => {
          mine.to = at;
          showPoint(at, mine.from);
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
      paint(pane, ctx, pixel);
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
    },
    cancel: () => mover.stepBack() || dropBox(),
  };
}

/** Begins a box at the crosshair. The next click ends it. */
export function startBox(): void {
  if (!page.canEdit) return;
  const from = there() ?? step(0, 0);
  if (!from) return;
  box = { pane: from.pane, from: from.at, to: from.at, drag: false };
  begin("Select in a Box", "Click or Enter ends it");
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
