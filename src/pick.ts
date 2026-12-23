// What is at a point of a drawing.
import { onText } from "./kiviewer/draw.js";
import { dist, rotate } from "./kiviewer/model.js";
import type { Block, Doc, Item, Part, Point, Selection } from "./types.ts";

/** How far a point is from the middle of a line, or from the edge of one with a width. */
function gap(i: Item, q: Point): number {
  let least = Infinity;
  for (let j = 1; j < i.points!.length; j++) {
    const [a, b] = [i.points![j - 1]!, i.points![j]!], [dx, dy] = [b[0] - a[0], b[1] - a[1]];
    const t = Math.max(0, Math.min(1, ((q[0] - a[0]) * dx + (q[1] - a[1]) * dy) / (dx * dx + dy * dy || 1)));
    least = Math.min(least, dist([a[0] + t * dx, a[1] + t * dy], q));
  }
  return least - (i.width ?? 0) / 2;
}

function inside(points: Point[], [x, y]: Point): boolean {
  let odd = false;
  for (let i = 0, j = points.length - 1; i < points.length; j = i++) {
    const [a, b] = points[i]!, [c, d] = points[j]!;
    if (b > y !== d > y && x < ((c - a) * (y - b)) / (d - b) + a) odd = !odd;
  }
  return odd;
}

export function onPad(i: Item, q: Point, tolerance: number): boolean {
  const own = rotate([q[0] - i.x, q[1] - i.y], -(i.angle ?? 0)) as Point;
  if (i.hole && Math.abs(own[0]) < i.hole / 2 && Math.abs(own[1]) < (i.slot || i.hole) / 2) return true;
  if (i.shapes) return i.shapes.some((s) => inside(s, own));
  const [sx, sy] = i.shift ?? [0, 0];
  return Math.abs(own[0] - sx) < i.w! / 2 + tolerance && Math.abs(own[1] - sy) < i.h! / 2 + tolerance;
}

const inBox = (p: Part, [x, y]: Point, more: number) => Math.abs(p.x - x) < p.w / 2 + more && Math.abs(p.y - y) < p.h / 2 + more;

/** Whether an item is to be seen. */
export const shown = (i: Item, hidden: ReadonlySet<string>) => !hidden.has(i.layer) && !(i.side && hidden.has(i.side)) && !(i.reference && hidden.has("References"));

/**
 * Everything at a point, what most likely was meant first. A part comes before the tracks that cross it, and one on
 * the side that is shown before one on the other side. Clicking again goes down the list.
 */
export function at(doc: Doc, q: Point, hidden: ReadonlySet<string>, tolerance: number, flipped: boolean): Selection[] {
  const found: Selection[] = [];
  const add = (type: Selection["type"], key: string | undefined) => {
    if (key && !found.some((f) => f.type === type && f.key === key)) found.push({ type, key });
  };
  const items = doc.items.filter((i) => shown(i, hidden));
  const texts = items.filter((i) => i.str && (i.ref || i.net) && onText(i, q));
  const lines = items
    .filter((i) => i.points && i.net && !i.zone)
    .map((i) => ({ net: i.net!, gap: gap(i, q) }))
    .filter((l) => l.gap < tolerance)
    .sort((a, b) => a.gap - b.gap);
  const parts = doc.parts.filter((p) => inBox(p, q, 0.12)).sort((a, b) => a.w * a.h - b.w * b.h);

  if (doc.schematic) {
    // Wires end inside the box of a symbol. On the wire it is the wire.
    const close = Math.min(tolerance, 0.45);
    for (const l of lines) if (l.gap <= close) add("net", l.net);
    for (const t of texts) add(t.net ? "net" : "ref", t.net ?? t.ref);
    for (const p of parts) add("ref", p.ref);
    const block = blockAt(doc, q);
    if (block) add("sheet", block.uuid);
    for (const l of lines) add("net", l.net);
    return found;
  }

  const [near, far] = flipped ? ["B.Cu", "F.Cu"] : ["F.Cu", "B.Cu"];
  const pads = items.filter((i) => i.w && onPad(i, q, 0.05));
  const onSide = (side: string) => {
    for (const i of pads) if (i.ref && i.side === side) add("ref", i.ref);
    for (const t of texts) if (t.layer.startsWith(side[0]!)) add("ref", t.ref);
    if (!hidden.has(side)) for (const p of parts) if (p.side === side) add("ref", p.ref);
  };
  for (const i of pads) if (i.ref && !i.side) add("ref", i.ref);
  onSide(near!);
  for (const i of pads) if (!i.ref) add("net", i.net); // vias
  for (const l of lines) if (l.gap <= 0) add("net", l.net);
  onSide(far!);
  for (const l of lines) add("net", l.net);
  for (const i of pads) add("net", i.net);
  return found;
}

export const blockAt = (doc: Doc, [x, y]: Point): Block | undefined => doc.blocks?.find((b) => x >= b.x && x <= b.x + b.w && y >= b.y && y <= b.y + b.h);
