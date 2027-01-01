// Draws a board or a sheet. KiViewer draws every item by itself in every frame, which gave 27 to 30 frames a second
// for a large board in the app's window. Here the items that look the same are put together once, by area, and a frame
// draws those that are in view. An edit has only those put together again that it touches.
import { INK, layerColour, type Theme } from "./colours.ts";
import { type Grid, spacing } from "./grid.ts";
import { lettering, writeText } from "./kiviewer/draw.js";
import { contours, rad } from "./kiviewer/model.js";
import { type Box4, outlines, reach } from "./outline.ts";
import { unpacked } from "./picture.ts";
import { piecesOf } from "./select.ts";
import { matrixOf, type Step, through } from "./steps.ts";
import type { Doc, Item, Piece, Point, Selection } from "./types.ts";
import { difference } from "./where.ts";

/** Items drawn in one go. Lengths are in millimetres. */
interface Batch {
  /** What they have in common. */
  key: string;
  items: Item[];
  order: number;
  /** Not drawn if one of these is hidden. */
  layers: string[];
  path: Path2D;
  /** The layer that gives the colour, or a colour. */
  ink: string;
  fill: boolean;
  alpha: number;
  width: number;
  /** The thinnest line, in pixels of the screen. */
  least: number;
  dash: number[];
  box: Box4;
  /** Text in a font of the system. It can't be put together with others. */
  text?: Item;
  picture?: Item;
}

export interface View {
  /** The point in the middle of the picture, and pixels for each millimetre. */
  x: number;
  y: number;
  scale: number;
  flipped: boolean;
}

export interface Look {
  hidden: ReadonlySet<string>;
  selection: Selection;
  /** Has everything else go back behind what is selected. */
  dim: boolean;
  theme: Theme;
  /** Dots for it, if it shows. */
  grid: Grid | null;
}

/** Points of the screen between two dots of the grid, at least. */
const APART = 11;

/** Areas across the longer side. */
const AREAS = 5;

type LookOf = Omit<Batch, "key" | "items" | "path" | "box">;

const numbers = new WeakMap<Item, number>();
let last = 0;
/** For what can't be put together with others. */
function numberOf(i: Item): number {
  let n = numbers.get(i);
  if (!n) numbers.set(i, (n = ++last));
  return n;
}

class Batches {
  private all = new Map<string, Batch>();
  /** The batches that each piece is in. */
  private where = new Map<Piece, Set<string>>();
  private list: Batch[] | null = null;
  private doc: Doc;
  private flipped: boolean;
  /** How large an area is. */
  private size: number;

  constructor(doc: Doc, flipped: boolean, size = Math.max(doc.box.w, doc.box.h) / AREAS) {
    this.doc = doc;
    this.flipped = flipped;
    this.size = size;
  }

  /** The same without some pieces and with others. Batches with none of them are shared. */
  with(doc: Doc, gone: ReadonlySet<Piece>, added: Piece[] = []): Batches {
    const made = new Batches(doc, this.flipped, this.size), next = new Batches(doc, this.flipped, this.size);
    for (const p of added) for (const i of p.items) made.add(i);
    const keys = new Set(made.all.keys());
    for (const p of gone) for (const key of this.where.get(p) ?? []) keys.add(key);
    const others = new Set<Item>();
    for (const key of keys) for (const i of this.all.get(key)?.items ?? []) if (!i.from || !gone.has(i.from)) others.add(i);
    for (const i of others) made.add(i);
    next.all = new Map(this.all);
    for (const key of keys) {
      const batch = made.all.get(key);
      if (batch) next.all.set(key, batch);
      else next.all.delete(key);
    }
    next.where = new Map(this.where);
    for (const p of gone) next.where.delete(p);
    for (const p of added) if (made.where.has(p)) next.where.set(p, made.where.get(p)!);
    return next;
  }

  private put(key: string, i: Item, batch: () => Omit<Batch, "key" | "items">): Batch {
    let b = this.all.get(key);
    if (!b) this.all.set(key, (b = { ...batch(), key, items: [] }));
    if (b.items.at(-1) !== i) b.items.push(i);
    if (i.from) {
      const keys = this.where.get(i.from);
      if (keys) keys.add(key);
      else this.where.set(i.from, new Set([key]));
    }
    return b;
  }

  /** The batch for things that look like this, in the area of the point. */
  private get(i: Item, look: LookOf, at: Box4): Path2D {
    const { size } = this;
    const area = [(at[0] + at[2]) / 2, (at[1] + at[3]) / 2].map((v) => Math.floor(v / size));
    const key = [look.order, look.layers, look.ink, look.fill, look.alpha, look.width, look.least, look.dash, area].join("|");
    const batch = this.put(key, i, () => ({ ...look, path: new Path2D(), box: [Infinity, Infinity, -Infinity, -Infinity] })), b = batch.box;
    batch.box = [Math.min(b[0], at[0]), Math.min(b[1], at[1]), Math.max(b[2], at[2]), Math.max(b[3], at[3])];
    return batch.path;
  }

  /** Drawn from the back to the front, as seen from the side that is shown. */
  private order(i: Item): number {
    if (i.picture) return -3;
    if (i.layer === "Drawing sheet") return -2;
    if (i.body) return -1;
    const copper = this.doc.copper;
    const depth = (layer: string) => {
      const n = copper.indexOf(layer);
      return n < 0 ? 0 : this.flipped ? n + 1 : copper.length - n;
    };
    if (i.zone) return 10 * depth(i.layer);
    if (i.track) return 10 * depth(i.layer) + 1;
    if (i.layer === "Pads") return i.side?.endsWith(".Cu") && copper.includes(i.side) ? 10 * depth(i.side) + 2 : 900;
    if (i.layer === "Vias") return i.side ? 10 * depth(i.side) + 3 : 901;
    const far = !this.doc.schematic && i.layer.startsWith(this.flipped ? "F." : "B.");
    return (far ? 5 : 1000) + (i.noConnect ? 3 : i.str !== undefined ? 2 : 1);
  }

  add(i: Item, found = false): void {
    const { doc } = this;
    const layers = [i.layer, ...(i.reference ? ["References"] : []), ...(i.zone ? ["Zones"] : []), ...(i.side ? [i.side] : [])];
    const near = i.layer === (this.flipped ? "B.Cu" : "F.Cu");
    const alpha = i.zone ? (found ? 0.55 : 0.24) : i.track && !found ? (near ? 0.9 : 0.7) : i.dim && !found ? 0.5 : 1;
    // A pad on the other side has the colour of its copper, to tell it from those on this side.
    const other = i.side && i.side !== (this.flipped ? "B.Cu" : "F.Cu");
    const look = { order: this.order(i), layers, ink: found ? "found" : (i.ink ?? (other ? i.side! : i.layer)), fill: false, alpha, width: 0, least: 0, dash: [] as number[] };

    if (i.picture) {
      const w = i.wide! / 2, h = i.high! / 2;
      this.put(`picture ${numberOf(i)}`, i, () => ({ ...look, path: new Path2D(), box: [i.x - w, i.y - h, i.x + w, i.y + h], picture: i }));
    } else if (i.noConnect) {
      const r = 0.61, path = this.get(i, { ...look, width: 0.1524, least: 1.25 }, around(i.x, i.y, r));
      path.moveTo(i.x - r, i.y - r); path.lineTo(i.x + r, i.y + r);
      path.moveTo(i.x - r, i.y + r); path.lineTo(i.x + r, i.y - r);
    } else if (i.str !== undefined) {
      const letters = lettering(i);
      if (!letters) {
        if (i.str) this.put(`text ${numberOf(i)}`, i, () => ({ ...look, ink: found ? "foundText" : look.ink, path: new Path2D(), box: roomFor(i), text: i }));
        return;
      }
      const { x, y, w, h } = letters.box, place = matrix(i, i.mirror), at = around(i.x, i.y, Math.hypot(Math.abs(x) + w, Math.abs(y) + h));
      if (i.knockout || found) {
        const m = i.pen! / 2 + i.size! / 9, plate = new Path2D();
        plate.rect(x - w / 2 - m, y - h / 2 - m, w + 2 * m, h + 2 * m);
        // What is selected has its ground behind its lines, so that it hides none of them.
        this.get(i, { ...look, fill: true, ...(!i.knockout && { ink: "foundGround", order: -1.5 }) }, at).addPath(plate, place);
        look.ink = !i.knockout ? "foundText" : found ? "foundKnockout" : "knockout";
        look.order += 0.5;
      }
      const strokes = new Path2D();
      for (const line of letters.strokes) line.forEach(([u, v]: [number, number], n: number) => (n ? strokes.lineTo(u, v) : strokes.moveTo(u, v)));
      this.get(i, { ...look, width: i.pen!, least: 0.8 }, at).addPath(strokes, place);
    } else if (i.shapes || i.w) {
      this.pad(i, look, found);
    } else if (i.points?.length) {
      const at = extent(i.points), dash = i.dash ?? [];
      const width = (i.width || 0.13) * (found && !i.fill ? 1.45 : 1);
      const least = doc.schematic ? (found && /^(Wires|Buses)$/.test(i.layer) ? 2.5 : i.busEntry ? 1.25 : 1) : 0.5;
      if (i.fill) area(this.get(i, { ...look, ink: i.body ? (found ? "foundBody" : "body") : look.ink, fill: true }, at), i.points);
      if (!i.solid && !(i.zone && i.fill)) line(this.get(i, { ...look, width, least, dash }, at), i.points, false);
    }
  }

  private pad(i: Item, look: LookOf, found: boolean): void {
    const place = matrix(i), reach = around(i.x, i.y, Math.hypot(i.w ?? 0, i.h ?? 0) / 2 + Math.hypot(...(i.shift ?? [0, 0])));
    if (!i.npth) {
      const land = new Path2D();
      for (const s of i.shapes ?? []) area(land, s);
      if (!i.shapes) {
        const [sx, sy] = i.shift ?? [0, 0], w = i.w!, h = i.h!;
        land.roundRect(sx - w / 2, sy - h / 2, w, h, i.round ? Math.min(w, h) / 2 : (i.radius ?? 0));
      }
      this.get(i, { ...look, fill: true }, reach).addPath(land, place);
    }
    if (i.hole) {
      const high = i.slot || i.hole, hole = new Path2D();
      hole.roundRect(-i.hole / 2, -high / 2, i.hole, high, Math.min(i.hole, high) / 2);
      // A hole goes through everything, also when its pad is under another one.
      this.get(i, { ...look, order: 950, ink: "hole", fill: true }, reach).addPath(hole, place);
      if (i.npth) this.get(i, { ...look, order: 951, ink: found ? "found" : "Edge.Cuts", width: 0.08, least: 1 }, reach).addPath(hole, place);
    }
  }

  /** In the order to draw them. */
  done(): Batch[] {
    return (this.list ??= [...this.all.values()].sort((a, b) => a.order - b.order || (a.key < b.key ? -1 : 1)));
  }
}

/** The size of text in a font of the system isn't known. This is enough. */
const roomFor = (i: Item): Box4 => around(i.x, i.y, i.size! * (i.str!.length + 1));
const meet = (a: Box4, b: Box4) => a[0] <= b[2] && a[2] >= b[0] && a[1] <= b[3] && a[3] >= b[1];
/** How far a piece is drawn, also with the frame and the ground that it has while it is selected. */
function roomOf(p: Piece): Box4 {
  const box = reach(p.items.flatMap(outlines)), all = [box, ...p.items.filter((i) => i.str !== undefined && !lettering(i)).map(roomFor)];
  const size = Math.max(0, ...p.items.map((i) => i.size ?? 0)), m = 1 + size / 4;
  return [Math.min(...all.map((b) => b[0])) - m, Math.min(...all.map((b) => b[1])) - m, Math.max(...all.map((b) => b[2])) + m, Math.max(...all.map((b) => b[3])) + m];
}

const around = (x: number, y: number, r: number): Box4 => [x - r, y - r, x + r, y + r];
function extent(points: [number, number][]): Box4 {
  const box: Box4 = [Infinity, Infinity, -Infinity, -Infinity];
  for (const [x, y] of points) {
    if (x < box[0]) box[0] = x;
    if (y < box[1]) box[1] = y;
    if (x > box[2]) box[2] = x;
    if (y > box[3]) box[3] = y;
  }
  return box;
}
function matrix(i: Item, mirror = false): DOMMatrix2DInit {
  const c = Math.cos((i.angle ?? 0) * rad), s = Math.sin((i.angle ?? 0) * rad), m = mirror ? -1 : 1;
  return { a: c * m, b: s * m, c: -s, d: c, e: i.x, f: i.y };
}
function line(path: Path2D, points: [number, number][], close: boolean): void {
  points.forEach(([x, y], n) => (n ? path.lineTo(x, y) : path.moveTo(x, y)));
  if (close) path.closePath();
}
/** An area, always the same way around: two that overlap would leave a hole where they do otherwise. */
function area(path: Path2D, points: [number, number][]): void {
  let twice = 0;
  points.forEach(([x, y], n) => {
    const [u, v] = points[(n + 1) % points.length]!;
    twice += x * v - u * y;
  });
  line(path, twice < 0 ? points.toReversed() : points, true);
}

/** How batches are drawn: `scale` is the pixels for a millimetre, and `pixel` those for a point of the screen. */
interface Way {
  scale: number;
  pixel: number;
  hidden: ReadonlySet<string>;
  theme: Theme;
  /** Only what is in one of these is needed. */
  seen?: Box4[];
  dim?: number;
  changed: () => void;
}

function draw(ctx: CanvasRenderingContext2D, batches: Batch[], { scale, pixel, hidden, theme, seen, dim = 1, changed }: Way): void {
  const ink = INK[theme];
  const colour = (name: string) => (name in ink ? String(ink[name as keyof typeof ink]) : name.startsWith("#") ? name : layerColour(name, theme));
  for (const b of batches) {
    if (seen && !seen.some((s) => meet(b.box, s))) continue;
    if (b.layers.some((l) => hidden.has(l))) continue;
    ctx.globalAlpha = b.alpha * (b.ink === "hole" || b.ink === "body" ? 1 : dim);
    if (b.picture) {
      const { x, y, wide, high, picture } = b.picture, bitmap = unpacked(picture!, changed);
      if (bitmap) ctx.drawImage(bitmap, x - wide! / 2, y - high! / 2, wide!, high!);
    } else if (b.text) {
      // Its size isn't known, so the ground of what is selected is a glow.
      ctx.shadowColor = b.ink === "foundText" ? ink.foundGround : "transparent";
      ctx.shadowBlur = (b.text.size! * scale) / 2;
      for (let n = b.ink === "foundText" ? 4 : 1; n--; ) writeText(ctx, b.text, colour(b.ink));
      ctx.shadowColor = "transparent";
    } else if (b.fill) {
      ctx.fillStyle = colour(b.ink);
      ctx.fill(b.path);
    } else {
      ctx.strokeStyle = colour(b.ink);
      ctx.lineWidth = Math.max(b.width, (b.least * pixel) / scale);
      ctx.setLineDash(b.dash);
      ctx.stroke(b.path);
    }
  }
  ctx.setLineDash([]);
  ctx.globalAlpha = 1;
}

const across = (layer: string) => (/^[FB]\./.test(layer) ? (layer.startsWith("F") ? "B" : "F") + layer.slice(1) : layer);

/** Things by themselves, turned and mirrored, to draw them over the picture wherever they are taken. */
export class Loose {
  private steps: Step[];
  private shapes: Batch[];
  /** On a sheet, text stays the right way around. */
  private texts: Batch[];

  constructor(doc: Doc, pieces: Iterable<Piece>, steps: Step[], flipped: boolean) {
    this.steps = steps;
    const [shapes, texts] = [new Batches(doc, flipped), new Batches(doc, flipped)], to = through(steps), [a, b] = matrixOf(steps);
    const over = !doc.schematic && steps.filter((s) => "mirror" in s).length % 2 === 1;
    for (const p of pieces)
      for (const i of p.items) {
        if (i.str === undefined || !doc.schematic) shapes.add(over ? { ...i, layer: across(i.layer), ...(i.side && { side: across(i.side) }) } : i, true);
        else {
          const [x, y] = to([i.x, i.y]), turned = Math.abs(b) > Math.abs(a);
          texts.add({ ...i, x, y, angle: turned ? (i.angle ? 0 : -90) : i.angle }, true);
        }
      }
    [this.shapes, this.texts] = [shapes.done(), texts.done()];
  }

  /** The drawing's own place and scale are set already. */
  paint(ctx: CanvasRenderingContext2D, by: Point, way: Omit<Way, "changed">): void {
    const all = { ...way, changed: () => {} };
    ctx.save();
    ctx.lineJoin = ctx.lineCap = "round";
    ctx.translate(...by);
    draw(ctx, this.texts, all);
    ctx.transform(...matrixOf(this.steps));
    draw(ctx, this.shapes, all);
    ctx.restore();
  }
}

const NOTHING: ReadonlySet<Piece> = new Set();
/** More places than this are painted as one. */
const MANY = 12;
const sameGrid = (a: Grid | null, b: Grid | null) => a === b || (a !== null && b !== null && a.size === b.size && a.origin[0] === b.origin[0] && a.origin[1] === b.origin[1]);

/** Further than anybody looks, in millimetres. */
const FAR = 1e4;
function boardOf(doc: Doc): Path2D | null {
  // With nothing on it yet there is no board, only the page.
  if (doc.schematic || doc.page) return null;
  const board = new Path2D();
  if (doc.alone) return board.rect(-FAR, -FAR, 2 * FAR, 2 * FAR), board;
  const edges = contours(doc.items), b = doc.box;
  for (const e of edges) line(board, e, true);
  if (!edges.length) board.rect(b.x - b.w / 2, b.y - b.h / 2, b.w, b.h);
  return board;
}

/** The places where a picture is no longer right, or null if that is all of it. */
export type Stale = Box4[] | null;

export class Scene {
  private sides = new Map<boolean, Batches>();
  /** The same without what is taken out of it. */
  private rest = new Map<boolean, Batches>();
  private without = NOTHING;
  private found: { of: Selection; flipped: boolean; batches: Batch[] } | null = null;
  private board: Path2D | null;

  doc: Doc;
  /** When there is more to draw than before. */
  private changed: () => void;

  constructor(doc: Doc, changed: () => void = () => {}) {
    this.doc = doc;
    this.changed = changed;
    this.board = boardOf(doc);
  }

  /** The drawing as it is after an edit. */
  become(doc: Doc): Stale {
    const { gone, added } = difference(this.doc, doc), all = [...gone, ...added], out = new Set(gone);
    this.doc = doc;
    this.rest.clear();
    this.found = null;
    if (!doc.schematic && all.some((p) => p.items.some((i) => i.layer === "Edge.Cuts"))) this.board = boardOf(doc);
    // With most of it others, it is quicker to begin again.
    if (all.length > doc.pieces.size / 4) return this.sides.clear(), null;
    for (const [flipped, side] of this.sides) this.sides.set(flipped, side.with(doc, out, added));
    return all.map(roomOf);
  }

  /** Takes things out of the picture while they are somewhere else. */
  take(pieces: ReadonlySet<Piece>): Box4[] {
    const before = this.without, changed = [...[...pieces].filter((p) => !before.has(p)), ...[...before].filter((p) => !pieces.has(p))];
    if (!changed.length) return [];
    this.without = new Set(pieces);
    this.rest.clear();
    this.found = null;
    return changed.map(roomOf);
  }

  private batches(flipped: boolean): Batch[] {
    let side = this.sides.get(flipped);
    if (!side) {
      side = new Batches(this.doc, flipped);
      for (const i of this.doc.items) side.add(i);
      this.sides.set(flipped, side);
    }
    if (!this.without.size) return side.done();
    let rest = this.rest.get(flipped);
    if (!rest) this.rest.set(flipped, (rest = side.with(this.doc, this.without)));
    return rest.done();
  }

  private selected(of: Selection, flipped: boolean): Batch[] {
    if (this.found?.of !== of || this.found.flipped !== flipped) {
      const all = new Batches(this.doc, flipped);
      const nets = new Set(of.filter((s) => s.type === "net").map((s) => s.key)), items = new Set(piecesOf(this.doc, of).flatMap((p) => (this.without.has(p) ? [] : p.items)));
      if (nets.size) for (const i of this.doc.items) if (i.net && nets.has(i.net) && !(i.from && this.without.has(i.from))) items.add(i);
      for (const i of items) all.add(i, true);
      this.found = { of, flipped, batches: all.done() };
    }
    return this.found.batches;
  }

  /** What another look changes. */
  between(before: Look, now: Look): Stale {
    const dims = (l: Look) => l.dim && l.selection.length > 0, net = (l: Look) => l.selection.some((s) => s.type === "net");
    if (before.theme !== now.theme || dims(before) || dims(now) || net(before) || net(now) || !sameGrid(before.grid, now.grid)) return null;
    if (before.hidden.size !== now.hidden.size || [...now.hidden].some((l) => !before.hidden.has(l))) return null;
    const [was, is] = [before, now].map((l) => new Set(piecesOf(this.doc, l.selection))) as [Set<Piece>, Set<Piece>];
    return [...[...was].filter((p) => !is.has(p)), ...[...is].filter((p) => !was.has(p))].map(roomOf);
  }

  /** `width` and `height` are the picture's, in pixels. `pixel` is the size of a point of the screen in them. */
  paint(ctx: CanvasRenderingContext2D, width: number, height: number, pixel: number, view: View, look: Look, stale: Stale = null): void {
    const { scale, flipped } = view, w = width / 2 / scale, h = height / 2 / scale, all: Box4 = [view.x - w, view.y - h, view.x + w, view.y + h];
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    if (!stale) return this.fill(ctx, width, height, pixel, view, look, [all]);
    // Whole pixels, and some more for lines that are thicker on the screen than on the board.
    const m = 3 * pixel, clip = new Path2D(), boxes: Box4[] = [];
    for (const box of stale.length > MANY ? [stale.reduce((a, b) => [Math.min(a[0], b[0]), Math.min(a[1], b[1]), Math.max(a[2], b[2]), Math.max(a[3], b[3])])] : stale) {
      if (!meet(box, all)) continue;
      const [near, far] = flipped ? [-box[2], -box[0]] : [box[0], box[2]], middle = flipped ? -view.x : view.x;
      const left = Math.floor((near - middle) * scale + width / 2 - m), right = Math.ceil((far - middle) * scale + width / 2 + m);
      const top = Math.floor((box[1] - view.y) * scale + height / 2 - m), bottom = Math.ceil((box[3] - view.y) * scale + height / 2 + m);
      clip.rect(left, top, right - left, bottom - top);
      const more = (m + 1) / scale;
      boxes.push([box[0] - more, box[1] - more, box[2] + more, box[3] + more]);
    }
    if (!boxes.length) return;
    ctx.save();
    ctx.clip(clip);
    this.fill(ctx, width, height, pixel, view, look, boxes);
    ctx.restore();
  }

  private fill(ctx: CanvasRenderingContext2D, width: number, height: number, pixel: number, view: View, { hidden, selection, dim, theme, grid }: Look, boxes: Box4[]): void {
    const { doc } = this, ink = INK[theme], { x, y, scale, flipped } = view;
    ctx.globalAlpha = 1;
    ctx.fillStyle = ink.back;
    ctx.fillRect(0, 0, width, height);
    const across = flipped ? -scale : scale;
    ctx.setTransform(across, 0, 0, scale, width / 2 - x * across, height / 2 - y * scale);
    ctx.lineJoin = ctx.lineCap = "round";
    if (this.board) {
      ctx.fillStyle = ink.board;
      ctx.fill(this.board, "evenodd");
    }
    const w = width / 2 / scale, h = height / 2 / scale, seen: Box4 = [x - w, y - h, x + w, y + h];
    if (grid) {
      const size = spacing(grid.size, (APART * pixel) / scale), [u, v] = grid.origin;
      const first = (at: number, from: number) => from + Math.ceil((at - from) / size) * size;
      const rows = new Path2D(), left = first(seen[0], u);
      for (let down = first(seen[1], v); down <= seen[3]; down += size) rows.moveTo(left, down), rows.lineTo(seen[2], down);
      ctx.strokeStyle = ink.grid;
      ctx.lineWidth = (1.5 * pixel) / scale;
      // A dash without a length is a dot, with the round ends that lines have here.
      ctx.setLineDash([0, size]);
      ctx.stroke(rows);
      ctx.setLineDash([]);
    }
    const found = this.selected(selection, flipped), picked = new Set(selection.length ? piecesOf(doc, selection).flatMap((p) => (this.without.has(p) ? [] : p.id)) : []);
    const way: Way = { scale, pixel, hidden, theme, seen: boxes, changed: this.changed };
    draw(ctx, this.batches(flipped), { ...way, dim: found.length && dim ? ink.dim : 1 });
    ctx.globalAlpha = 1;
    ctx.fillStyle = ink.sheet;
    for (const b of doc.blocks ?? []) if (picked.has(b.uuid)) ctx.fillRect(b.x, b.y, b.w, b.h);
    draw(ctx, found, way);
    if (picked.size) {
      ctx.strokeStyle = ink.found;
      ctx.lineWidth = (1.5 * pixel) / scale;
      for (const p of doc.parts) if (picked.has(p.uuid!)) ctx.strokeRect(p.x - p.w / 2 - 0.6, p.y - p.h / 2 - 0.6, p.w + 1.2, p.h + 1.2);
    }
  }
}
