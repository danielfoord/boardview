// What is at a point of a drawing, or in a box.
import { lettering, onText } from "./kiviewer/draw.js";
import { dist, rotate } from "./kiviewer/model.js";
import { type Box4, CROSS, inside, outlines, reach, touches, within } from "./outline.ts";
import { same, thing } from "./select.ts";
import type { Block, Doc, Item, Part, Piece, Point, Selected } from "./types.ts";
import { Where } from "./where.ts";

/** What can be found. */
export interface Ways {
  /** Layers that don't show. */
  hidden: ReadonlySet<string>;
  /** The board is seen from behind. */
  flipped?: boolean;
  can?: (p: Piece) => boolean;
  /** A single track or label comes before its net. */
  single?: boolean;
}

/** So many lines of an outline are looked at together. The fill of a zone can have a hundred thousand. */
const STRETCH = 32;
/** How far each stretch of a long outline reaches. */
const stretches = new WeakMap<Point[], Box4[]>();
function stretchesOf(points: Point[]): Box4[] {
  let all = stretches.get(points);
  if (!all) {
    all = [];
    for (let from = 0; from < points.length - 1; from += STRETCH) all.push(reach([{ points: points.slice(from, from + STRETCH + 1), area: false, pen: 0 }]));
    stretches.set(points, all);
  }
  return all;
}

/** How far a point is from the middle of a line, or from the edge of one with a width. Infinity if it is more than `most`. */
function gap(i: Item, q: Point, most: number): number {
  const points = i.points!, more = most + (i.width ?? 0) / 2, all = points.length > 2 * STRETCH ? stretchesOf(points) : null;
  let least = Infinity;
  for (let j = 1; j < points.length; j++) {
    const box = all && (j - 1) % STRETCH === 0 ? all[(j - 1) / STRETCH]! : null;
    if (box && (box[0] - more > q[0] || box[2] + more < q[0] || box[1] - more > q[1] || box[3] + more < q[1])) {
      j += STRETCH - 1;
      continue;
    }
    const [a, b] = [points[j - 1]!, points[j]!], [dx, dy] = [b[0] - a[0], b[1] - a[1]];
    const t = Math.max(0, Math.min(1, ((q[0] - a[0]) * dx + (q[1] - a[1]) * dy) / (dx * dx + dy * dy || 1)));
    least = Math.min(least, dist([a[0] + t * dx, a[1] + t * dy], q));
  }
  return least - (i.width ?? 0) / 2;
}

export function onPad(i: Item, q: Point, tolerance: number): boolean {
  const own = rotate([q[0] - i.x, q[1] - i.y], -(i.angle ?? 0)) as Point;
  if (i.hole && Math.abs(own[0]) < i.hole / 2 && Math.abs(own[1]) < (i.slot || i.hole) / 2) return true;
  if (i.shapes) return i.shapes.some((s) => inside(s, own));
  const [sx, sy] = i.shift ?? [0, 0];
  return Math.abs(own[0] - sx) < i.w! / 2 + tolerance && Math.abs(own[1] - sy) < i.h! / 2 + tolerance;
}

const inBox = (p: Part, [x, y]: Point, more: number) => Math.abs(p.x - x) < p.w / 2 + more && Math.abs(p.y - y) < p.h / 2 + more;

/** How far each piece reaches. */
const extents = new Where<Piece>((p) => {
  const box = reach(p.items.flatMap(outlines));
  // Text in a font of the system counts as if it weren't turned.
  for (const i of p.items) if (i.str !== undefined && !lettering(i)) grow(box, i, Math.max(i.str.length * i.size! * 0.36, i.size! * 0.65));
  return box[0] <= box[2] ? [[box, p]] : [];
});
function grow(box: Box4, { x, y }: Item, r: number): void {
  [box[0], box[1], box[2], box[3]] = [Math.min(box[0], x - r), Math.min(box[1], y - r), Math.max(box[2], x + r), Math.max(box[3], y + r)];
}

/** On a large board that takes a moment the first time. */
export const readyToPick = (doc: Doc): void => void extents.in(doc);

/** The pieces that may be in a box, in the order of the file. */
function around(doc: Doc, box: Box4): Piece[] {
  const { near, order } = extents.in(doc);
  return [...near.at(box)].sort((a, b) => order.get(a)! - order.get(b)!);
}

/** Whether an item is to be seen. */
export const shown = (i: Item, hidden: ReadonlySet<string>) => !hidden.has(i.layer) && !(i.side && hidden.has(i.side)) && !(i.reference && hidden.has("References")) && !(i.zone && hidden.has("Zones"));

/**
 * Everything at a point, what most likely was meant first. A part comes before the tracks that cross it, and one on
 * the side that is shown before one on the other side. Clicking again goes down the list.
 */
export function at(doc: Doc, q: Point, tolerance: number, { hidden, flipped = false, can = () => true, single = false }: Ways): Selected[] {
  const found: Selected[] = [];
  const put = (s: Selected) => void (found.some((f) => same(f, s)) || found.push(s));
  const piece = (i: Item) => put(thing(i.from!));
  /** With its net. */
  const line = (i: Item) => {
    if (single) piece(i);
    if (i.net) put({ type: "net", key: i.net });
    piece(i);
  };
  const more = Math.max(tolerance, CLOSE), pieces = around(doc, [q[0] - more, q[1] - more, q[0] + more, q[1] + more]).filter(can);
  const items = pieces.flatMap((p) => p.items.filter((i) => shown(i, hidden)));
  const texts = items.filter((i) => i.str && onText(i, q));
  const lines = items
    .filter((i) => i.points && !i.ref)
    .map((i) => ({ i, gap: i.fill && !i.zone && inside(i.points!, q) ? -1 : gap(i, q, tolerance) }))
    .filter((l) => l.gap < tolerance)
    .sort((a, b) => a.gap - b.gap);
  const isNet = (i: Item) => !!i.net && !i.zone;
  const allowed = (p: Part) => can(doc.pieces.get(p.uuid!) ?? NO_PIECE), own = (p: Part): Selected => ({ type: "ref", key: p.ref, ...(p.uuid && { id: p.uuid }) });
  const parts = doc.parts.filter((p) => inBox(p, q, 0.12) && allowed(p)).sort((a, b) => a.w * a.h - b.w * b.h);
  const rest = () => {
    for (const l of lines) piece(l.i);
    for (const i of items) if (i.picture && Math.abs(i.x - q[0]) < i.wide! / 2 && Math.abs(i.y - q[1]) < i.high! / 2) piece(i);
  };

  if (doc.schematic) {
    // Wires end inside the box of a symbol. On the wire it is the wire.
    const close = Math.min(tolerance, CLOSE);
    for (const i of items) if (i.noConnect && dist([i.x, i.y], q) < CROSS) piece(i);
    for (const l of lines) if (isNet(l.i) && l.gap <= close) line(l.i);
    for (const t of texts) if (t.ref) piece(t); else line(t);
    for (const p of parts) put(own(p));
    // Symbols of power aren't parts.
    for (const p of pieces) if (p.kind === "symbol" && !p.ref && within([q[0], q[1], q[0], q[1]], reach(solid(p, hidden).flatMap(outlines)))) put(thing(p));
    const block = blockAt(doc, q), sheet = block && doc.pieces.get(block.uuid);
    if (sheet && can(sheet)) put(thing(sheet));
    for (const l of lines) if (isNet(l.i)) line(l.i);
    rest();
    return found;
  }

  const [near, far] = flipped ? ["B.Cu", "F.Cu"] : ["F.Cu", "B.Cu"];
  const pads = items.filter((i) => i.w && onPad(i, q, 0.05));
  const onSide = (side: string) => {
    for (const i of pads) if (i.ref && i.side === side) piece(i);
    for (const t of texts) if (t.layer.startsWith(side[0]!)) piece(t);
    if (!hidden.has(side)) for (const p of parts) if (p.side === side) put(own(p));
  };
  for (const i of pads) if (i.ref && !i.side) piece(i);
  for (const l of lines) if (!isNet(l.i) && !l.i.zone && !l.i.fill && l.gap <= 0) piece(l.i);
  onSide(near!);
  for (const i of pads) if (!i.ref) line(i); // vias
  for (const l of lines) if (isNet(l.i) && l.gap <= 0) line(l.i);
  onSide(far!);
  for (const t of texts) piece(t);
  for (const l of lines) if (isNet(l.i)) line(l.i);
  for (const i of pads) if (i.net) put({ type: "net", key: i.net });
  // The fill of a zone is under everything, so only its edge counts.
  lines.sort((a, b) => Number(!!a.i.zone) - Number(!!b.i.zone));
  rest();
  return found;
}
/** In millimetres: at a wire, only this close to it is it the wire rather than a symbol. */
const CLOSE = 0.45;
const NO_PIECE: Piece = { id: "", kind: "", locked: false, items: [] };

/** What counts when a box is drawn around a piece: of a part not its texts. */
function solid(p: Piece, hidden: ReadonlySet<string>): Item[] {
  const seen = p.items.filter((i) => shown(i, hidden));
  const own = p.ref || p.kind === "symbol" || p.kind === "sheet" ? seen.filter((i) => i.str === undefined) : seen;
  return own.length ? own : seen;
}

/** The pieces that are completely in a box, or with `touching` also those that are partly in it. */
export function inArea(doc: Doc, box: Box4, touching: boolean, { hidden, can = () => true }: Ways): Selected[] {
  const found: Selected[] = [];
  for (const p of around(doc, box)) {
    if (!can(p)) continue;
    const all = solid(p, hidden).flatMap(outlines);
    if (all.length && (touching ? all.some((o) => touches(o, box)) : within(reach(all), box))) found.push(thing(p));
  }
  return found;
}

export function everything(doc: Doc, ways: Ways): Selected[] {
  return inArea(doc, [-Infinity, -Infinity, Infinity, Infinity], false, ways);
}

export const blockAt = (doc: Doc, [x, y]: Point): Block | undefined => doc.blocks?.find((b) => x >= b.x && x <= b.x + b.w && y >= b.y && y <= b.y + b.h);
