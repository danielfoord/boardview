// What else has to change on a sheet when things on it move, so that what was connected stays connected.
import { Near } from "./near.ts";
import type { Box4 } from "./outline.ts";
import type { Doc, Piece, Point } from "./types.ts";

/** A wire or a bus. KiCad has each straight piece as one of its own. */
export interface Line {
  from: Piece | null;
  bus: boolean;
  ends: [Point, Point];
}

/** A place where something connects. Pins hold on to it: those of symbols, of sheets, and the ends of a bus entry. */
export interface Spot {
  from: Piece | null;
  at: Point;
  kind: "pin" | "label" | "junction" | "cross";
  /** Of a pin of a symbol the way to go from it, and not over the symbol. */
  out?: Point;
  /** Of a bus entry whether this end is on the bus, where no wire connects. */
  bus?: boolean;
}

export type Thing = Line | Spot;
export const isLine = (t: Thing): t is Line => "ends" in t;

/** KiCad's own unit on a sheet, in millimetres. */
const UNIT = 1e-4;
const key = ([x, y]: Point) => `${Math.round(x / UNIT)},${Math.round(y / UNIT)}`;
const tidy = (v: number) => Math.round(v / UNIT) * UNIT;
export const meet = (p: Point, q: Point): boolean => key(p) === key(q);
const far = (p: Point, q: Point) => Math.hypot(p[0] - q[0], p[1] - q[1]);

/** Whether a point is on a line, but not at its ends. */
function inside(p: Point, [a, b]: readonly [Point, Point]): boolean {
  const [x, y] = [b[0] - a[0], b[1] - a[1]], length = Math.hypot(x, y), [u, v] = [p[0] - a[0], p[1] - a[1]];
  const along = (u * x + v * y) / length;
  return Math.abs(u * y - v * x) / length < UNIT / 2 && along > UNIT / 2 && along < length - UNIT / 2;
}
const boxOf = (ends: readonly Point[]): Box4 => {
  const x = ends.map((p) => p[0]), y = ends.map((p) => p[1]);
  return [Math.min(...x) - UNIT, Math.min(...y) - UNIT, Math.max(...x) + UNIT, Math.max(...y) + UNIT];
};

/** The wires of a sheet and what they are connected to. */
export class Wiring {
  readonly things = new Set<Thing>();
  private near = new Near<Thing>();
  private known: Map<Thing, number> | null = null;
  /** The ends of each entry to a bus. */
  private entries = new Map<Piece, Spot[]>();

  add<T extends Thing>(t: T): T {
    this.known = null;
    if (!isLine(t) && t.from?.kind === "bus_entry") this.entries.set(t.from, [...(this.entries.get(t.from) ?? []), t]);
    this.things.add(t);
    this.near.add(boxOf(isLine(t) ? t.ends : [t.at]), t);
    return t;
  }

  remove(t: Thing): void {
    this.known = null;
    this.things.delete(t);
    if (!isLine(t) && t.from) this.entries.set(t.from, (this.entries.get(t.from) ?? []).filter((s) => s !== t));
  }

  /** What touches a box. */
  *around(box: Box4): Generator<Thing> {
    for (const t of this.near.at(box)) if (this.things.has(t)) yield t;
  }

  at(p: Point): { ends: Line[]; through: Line[]; spots: Spot[] } {
    const found = { ends: [] as Line[], through: [] as Line[], spots: [] as Spot[] };
    for (const t of this.around(boxOf([p]))) {
      if (!isLine(t)) meet(t.at, p) && found.spots.push(t);
      else if (t.ends.some((e) => meet(e, p))) found.ends.push(t);
      else if (inside(p, t.ends)) found.through.push(t);
    }
    return found;
  }

  /** Whether two places are connected. */
  joined(from: Point, to: Point): boolean {
    const open: Thing[] = Object.values(this.at(from)).flat(), found = new Set(open);
    for (let t = open.pop(); t; t = open.pop()) {
      if (contact(t, { from: null, at: to, kind: "pin" })) return true;
      for (const other of this.touching(t)) if (!found.has(other)) found.add(other), open.push(other);
    }
    return false;
  }

  /** Everything that touches a thing, and with `meets` also what only meets it, as a wire and a bus can. */
  *touching(t: Thing, meets = false): Generator<Thing> {
    for (const other of this.around(boxOf(isLine(t) ? t.ends : [t.at]))) if (other !== t && contact(t, other, meets)) yield other;
    if (!isLine(t) && t.from?.kind === "bus_entry") yield* this.throughEntry(t);
  }

  /** The other end of an entry, which is connected with this one if neither is on a bus. */
  private throughEntry(t: Spot): Spot[] {
    const ends = this.entries.get(t.from!) ?? [];
    return ends.some((e) => [...this.around(boxOf([e.at]))].some((o) => isLine(o) && o.bus && on(e.at, o))) ? [] : ends.filter((e) => e !== t);
  }

  /** Each thing with the number of what it is connected to. */
  groups(): ReadonlyMap<Thing, number> {
    if (this.known) return this.known;
    const found = new Map<Thing, number>();
    let count = 0;
    for (const start of this.things) {
      if (found.has(start)) continue;
      const open = [start];
      found.set(start, ++count);
      for (let t = open.pop(); t; t = open.pop())
        for (const other of this.touching(t)) if (!found.has(other)) found.set(other, count), open.push(other);
    }
    return (this.known = found);
  }
}

/** Wires that only cross have no contact, and a wire needs an entry to a bus. */
function contact(a: Thing, b: Thing, meets = false): boolean {
  if (!meets && a.bus !== undefined && b.bus !== undefined && a.bus !== b.bus) return false;
  if (!isLine(a)) return on(a.at, b);
  if (!isLine(b)) return on(b.at, a);
  return on(a.ends[0], b) || on(a.ends[1], b) || on(b.ends[0], a) || on(b.ends[1], a);
}
const on = (p: Point, t: Thing) => (isLine(t) ? meet(p, t.ends[0]) || meet(p, t.ends[1]) || inside(p, t.ends) : meet(p, t.at));

const SPOTS: Record<string, Spot["kind"]> = { junction: "junction", no_connect: "cross", label: "label", global_label: "label", hierarchical_label: "label", directive_label: "label", netclass_flag: "label" };

/** The point level with a pin, or in line with it, that is in the middle of its symbol. */
function beside(p: Piece, at: Point): Point | null {
  const drawn = p.items.flatMap((i) => (i.str === undefined ? (i.points ?? []) : []));
  if (!drawn.length) return null;
  const [left, top, right, bottom] = boxOf(drawn), [x, y] = [(left + right) / 2, (top + bottom) / 2], [u, v] = [Math.abs(at[0] - x), Math.abs(at[1] - y)];
  return Math.max(u, v) < UNIT ? null : u > v ? [x, at[1]] : [at[0], y];
}

function thingsOf(p: Piece): Thing[] {
  const points = p.items[0]?.points ?? [];
  if (p.kind === "wire" || p.kind === "bus") return points.slice(1).map((b, n) => ({ from: p, bus: p.kind === "bus", ends: [points[n]!, b] }));
  if (p.kind === "bus_entry") return [points[0]!, points.at(-1)!].map((at) => ({ from: p, at, kind: "pin" }));
  const kind = SPOTS[p.kind];
  if (kind) return p.at ? [{ from: p, at: p.at, kind }] : [];
  const pins = new Map<string, Spot>();
  for (const { joint: at, points } of p.items) {
    if (!at || pins.has(key(at))) continue;
    // That of a power symbol mostly has no length. It is on the side of the symbol that it points to.
    const inner = (points?.length === 2 && points.find((q) => !meet(q, at))) || (p.kind === "symbol" && beside(p, at)) || undefined;
    pins.set(key(at), { from: p, at, kind: "pin", ...(inner && { out: [at[0] - inner[0], at[1] - inner[1]] }) });
  }
  return [...pins.values()];
}

export function wiringOf(doc: Doc): Wiring {
  const all = new Wiring();
  for (const p of doc.pieces.values()) for (const t of thingsOf(p)) all.add(t);
  for (const t of all.things) {
    if (isLine(t) || t.from?.kind !== "bus_entry") continue;
    const { ends, through } = all.at(t.at);
    if (ends.length + through.length) t.bus = ![...ends, ...through].some((l) => !l.bus);
  }
  return all;
}

/** What changes with the things that move. */
export interface Changes {
  /** All that moves: what was to, and what comes along. */
  moved: Set<Piece>;
  /** Labels that go to another place on their wire. */
  shifted: { from: Piece; by: Point }[];
  /** Wires with other ends. */
  lines: { from: Piece; ends: [Point, Point] }[];
  removed: Piece[];
  added: { bus: boolean; ends: [Point, Point] }[];
  junctions: Point[];
}
export interface Followed extends Changes {
  /** How everything is then. */
  after: Wiring;
}

/** A label on a piece of wire this short comes along, and so does a loose end. A longer one is likely to be where it is for a reason. */
const SHORT = 12.7;
/** Where a wire can turn. */
const GRID = 1.27;
const MOST_TURNS = 60;
const WRONG = 9;

/** A wire that has to go to another place than before. */
interface Link {
  from: Point;
  to: Point;
  /** The one that is there. Null if it is a new one. */
  line: Line | null;
  bus: boolean;
  group: number;
  labels: Spot[];
}

/**
 * `to` says where a point goes when it moves. Without `wires` they stay where they are, and there are only junctions to
 * add or to remove. A short wire that leads nowhere comes along whole, unless its `ends` stay.
 */
export function follow(before: Wiring, moving: ReadonlySet<Piece>, to: (p: Point) => Point, wires = true, ends = false): Followed {
  const moved = new Set(moving), points = new Map<string, Point>(), goes = (t: Thing) => !!t.from && moved.has(t.from);
  const place = (p: Point): Point => to(p).map(tidy) as Point;
  const byPiece = new Map<Piece, Thing[]>();
  for (const t of before.things) if (t.from) byPiece.set(t.from, [...(byPiece.get(t.from) ?? []), t]);
  const groups = wires ? before.groups() : new Map<Thing, number>();

  /** The places where something that moves is connected to what stays. */
  const take = (piece: Piece) => {
    for (const t of byPiece.get(piece) ?? []) {
      if (!isLine(t)) {
        // A label on the middle of a wire can be somewhere else on it.
        if (/pin|junction/.test(t.kind) || before.at(t.at).ends.some((l) => !goes(l))) points.set(key(t.at), t.at);
        continue;
      }
      for (const e of t.ends) points.set(key(e), e);
      for (const other of before.touching(t)) for (const p of isLine(other) ? other.ends : [other.at]) if (inside(p, t.ends)) points.set(key(p), p);
    }
  };

  /** What hangs on a wire, as far as the next places that move. Null if it holds on to something that stays. */
  const hangs = (start: Line, at: Point): Set<Piece> | null => {
    const found = new Set<Thing>([start]), open: Thing[] = [start], leaves = new Map([[key(at), at]]), loose: Point[] = [], labels: Point[] = [];
    for (let t = open.pop(); t; t = open.pop()) {
      if (!isLine(t)) continue;
      for (const e of t.ends) {
        if (points.has(key(e))) leaves.set(key(e), e);
        else loose.push(e);
      }
      for (const other of before.touching(t)) {
        if (found.has(other) || goes(other)) continue;
        // What only meets it where something moves is another piece of wire.
        const shared = (isLine(other) ? other.ends : [other.at]).filter((p) => t!.from && (t as Line).ends.some((e) => meet(e, p)));
        if (shared.length && shared.every((p) => points.has(key(p)))) {
          if (!isLine(other) && other.kind === "pin") return null;
          continue;
        }
        if (!isLine(other) && other.kind === "pin") return null;
        if (!isLine(other) && other.kind === "label") labels.push(other.at);
        found.add(other);
        open.push(other);
      }
    }
    const close = (p: Point) => [...leaves.values()].some((l) => far(l, p) <= SHORT + UNIT);
    return labels.every(close) && (leaves.size > 1 || loose.every(close)) ? new Set([...found].map((t) => t.from!)) : null;
  };

  /** Whether something holds on to a place. Of a dot that is moved itself, the wires come along. */
  const holds = (at: Point): boolean => {
    const { ends, through, spots } = before.at(at), stays = (t: Thing) => !goes(t);
    return through.some(stays) || spots.some((s) => stays(s) && s.kind === "pin") || (ends.filter(stays).length > 1 && !spots.some((s) => s.kind === "junction" && moving.has(s.from!)));
  };
  /** A wire with both ends at places that move, and the labels on it. Null if something holds on to it. */
  const between = (line: Line): Set<Piece> | null => {
    if (!line.ends.every((e) => points.has(key(e)) && !holds(e))) return null;
    const on = [...before.touching(line)].filter((t) => !goes(t) && (isLine(t) ? t.ends : [t.at]).some((p) => inside(p, line.ends)));
    return on.every((t): t is Spot => !isLine(t) && t.kind !== "pin") ? new Set([line.from!, ...on.map((t) => t.from!)]) : null;
  };

  for (const p of moving) take(p);
  if (wires)
    for (let more = true; more; ) {
      more = false;
      for (const at of [...points.values()])
        for (const line of before.at(at).ends) {
          if (goes(line)) continue;
          const all = (ends ? null : hangs(line, at)) ?? between(line);
          for (const piece of all ?? []) moved.add(piece), take(piece), (more = true);
        }
    }

  const after = new Wiring(), links: Link[] = [], number = new Map<Thing, number>(), touched = new Map<string, Point>();
  /** The wires with other ends, and what they have become. Null for one that is gone. */
  const changed = new Map<Piece, [Point, Point] | null>(), now = new Map<Piece, Line>();
  const touch = (...all: Point[]) => all.forEach((p) => touched.set(key(p), p));
  const put = (t: Thing, group: number | undefined) => void (after.add(t), group !== undefined && number.set(t, group));
  const change = (line: Line, ends: [Point, Point]) => {
    const other = { ...line, ends };
    after.remove(line);
    put(other, number.get(line));
    changed.set(line.from!, ends);
    now.set(line.from!, other);
  };
  // Labels and dots come along with a place that nothing holds on to.
  if (wires) for (const at of points.values()) if (!holds(at)) for (const s of before.at(at).spots) moved.add(s.from!);
  for (const t of before.things) {
    if (!goes(t)) put(t, groups.get(t));
    else if (isLine(t)) put({ ...t, ends: [place(t.ends[0]), place(t.ends[1])] } satisfies Line, groups.get(t));
    else {
      const at = place(t.at), [x, y] = t.out ? to([t.at[0] + t.out[0], t.at[1] + t.out[1]]) : at;
      put({ ...t, at, ...(t.out && { out: [x - at[0], y - at[1]] as Point }) }, groups.get(t));
    }
  }

  for (const at of points.values()) {
    const next = place(at);
    touch(at, next);
    if (meet(at, next) || !wires) continue;
    const here = before.at(at), stays = (t: Thing) => !goes(t), ends = here.ends.filter(stays), through = here.through.filter(stays);
    const group = groups.get([...here.ends, ...here.through, ...here.spots][0]!)!;
    const pulls = [...here.ends, ...here.through, ...here.spots.filter((s) => /pin|junction/.test(s.kind))].filter(goes);
    if (holds(at)) {
      const lines = [...ends, ...through].map((l) => now.get(l.from!) ?? l);
      const bus = (pulls.find(isLine) ?? ends[0] ?? through[0])?.bus ?? false;
      if (pulls.length && !lines.some((l) => inside(next, l.ends) || l.ends.some((e) => meet(e, next)))) links.push({ from: at, to: next, line: null, bus, group, labels: [] });
      continue;
    }
    for (const was of ends) {
      // It can have been cut off at the other end already.
      const line = now.get(was.from!) ?? was;
      const other = meet(line.ends[0], at) ? line.ends[1] : line.ends[0];
      const on = [...before.touching(was)], held = on.flatMap((t) => (isLine(t) ? t.ends : t.kind === "pin" ? [t.at] : [])).filter((p) => inside(p, line.ends));
      const from = held.reduce((best, p) => (far(p, at) < far(best, at) ? p : best), other);
      const labels = on.filter((t): t is Spot => !isLine(t) && t.kind !== "pin" && !goes(t) && inside(t.at, [from, at]));
      touch(from);
      if (meet(from, other)) {
        after.remove(line);
        links.push({ from, to: next, line, bus: line.bus, group, labels });
      } else {
        change(line, [other, from]);
        links.push({ from, to: next, line: null, bus: line.bus, group, labels });
      }
    }
  }

  const shifted = new Map<Piece, Point>(), added: Followed["added"] = [];
  links.sort((a, b) => far(a.from, a.to) - far(b.from, b.to));
  const waiting = new Set(links);
  for (const link of links) {
    waiting.delete(link);
    const way: Point[] = after.joined(link.from, link.to) ? [link.from] : route(after, number, link, waiting, change, touch);
    way.slice(1).forEach((b, n) => {
      const ends: [Point, Point] = [way[n]!, b], line: Line = { from: n ? null : (link.line?.from ?? null), bus: link.bus, ends };
      put(line, link.group);
      if (line.from) changed.set(line.from, ends), now.set(line.from, line);
      else added.push({ bus: link.bus, ends });
    });
    if (way.length < 2 && link.line) changed.set(link.line.from!, null);
    for (const label of link.labels) {
      const at = nearest(way, label.at);
      if (meet(at, label.at)) continue;
      shifted.set(label.from!, [at[0] - label.at[0], at[1] - label.at[1]]);
      after.remove(label);
      put({ ...label, at }, link.group);
      touch(label.at, at);
    }
  }

  // Three or more that meet have a dot.
  const removed = [...changed].filter(([, ends]) => !ends).map(([from]) => from), junctions: Point[] = [];
  for (const t of after.things) {
    if (!isLine(t) || (t.from && !moved.has(t.from) && !changed.has(t.from))) continue;
    for (const other of after.touching(t)) for (const p of isLine(other) ? other.ends : [other.at]) if (inside(p, t.ends)) touch(p);
  }
  for (const p of touched.values()) {
    const { needed, dots } = dotAt(after, p);
    if (needed && !dots.length) junctions.push(p), after.add({ from: null, at: p, kind: "junction" });
    const spare = needed ? dots.slice(1) : dots;
    for (const dot of spare) if (dot.from && !moving.has(dot.from)) removed.push(dot.from), after.remove(dot);
  }
  const lines = [...changed].flatMap(([from, ends]) => (ends ? [{ from, ends }] : []));
  const gone = new Set(removed);
  return { moved: new Set([...moved].filter((p) => !gone.has(p))), shifted: [...shifted].map(([from, by]) => ({ from, by })), lines, removed, added, junctions, after };
}

/** Where wires have a corner or a loose end that can be taken hold of. What a pin holds stays with it. */
export function cornerAt(wiring: Wiring, at: Point, reach: number): Point | null {
  let best: Point | null = null, least = reach;
  for (const t of wiring.around([at[0] - reach, at[1] - reach, at[0] + reach, at[1] + reach])) {
    if (!isLine(t)) continue;
    for (const e of t.ends) if (far(e, at) < least && !wiring.at(e).spots.some((s) => s.kind === "pin")) [best, least] = [e, far(e, at)];
  }
  return best;
}
/** A corner goes somewhere else, and the wires that end there with it. */
export function followCorner(before: Wiring, at: Point, to: (p: Point) => Point): Followed {
  // As if there were a dot, and that were moved.
  const held: Piece = { id: "", kind: "junction", locked: false, at, items: [] }, all = copyOf(before), dot = all.add<Spot>({ from: held, at, kind: "junction" });
  const result = follow(all, new Set([held]), to, true, true), next = to(at).map(tidy) as Point, { after, moved, junctions } = result;
  all.remove(dot);
  moved.delete(held);
  for (const t of after.at(next).spots) if (t.from === held) after.remove(t);
  const { needed, dots } = dotAt(after, next);
  if (needed && !dots.length) junctions.push(next), after.add({ from: null, at: next, kind: "junction" });
  return result;
}

/** Whether three or more meet at a place, and the dots that are there. */
function dotAt(all: Wiring, p: Point): { needed: boolean; dots: Spot[] } {
  const { ends, through, spots } = all.at(p), dots = spots.filter((s) => s.kind === "junction"), pins = spots.filter((s) => s.kind === "pin" && s.from?.kind !== "bus_entry").length;
  const needed = [false, true].some((bus) => {
    const end = ends.filter((l) => l.bus === bus).length, past = through.filter((l) => l.bus === bus).length;
    // Where wires only cross, a dot would connect them.
    return end + past > 0 && end + 2 * past + pins > 2 && (end > 0 || pins > 0 || dots.length > 0);
  });
  return { needed, dots };
}

/** The dots that are needed once other things are on a sheet too. `to` says where they go. */
export function dotsFor(before: Wiring, others: { pieces: Iterable<Piece>; to: (p: Point) => Point }[]): Point[] {
  const after = copyOf(before), added = others.flatMap(({ pieces, to }) => placed(pieces, to));
  for (const t of added) after.add(t);
  return missingDots(after, added);
}

export function copyOf(wiring: Wiring): Wiring {
  const copy = new Wiring();
  for (const t of wiring.things) copy.add(t);
  return copy;
}
/** What is in pieces that are put somewhere. */
export function placed(pieces: Iterable<Piece>, to: (p: Point) => Point): Thing[] {
  const place = (p: Point): Point => to(p).map(tidy) as Point;
  return [...pieces].flatMap(thingsOf).map((t) => (isLine(t) ? { ...t, ends: [place(t.ends[0]), place(t.ends[1])] as [Point, Point] } : { ...t, at: place(t.at) }));
}

/** The dots that are needed for what was added, and aren't there. */
export function missingDots(after: Wiring, added: readonly Thing[]): Point[] {
  const found = new Map<string, Point>();
  for (const t of added) {
    const others = [...after.touching(t)].flatMap((o) => (isLine(o) ? o.ends.filter((e) => isLine(t) && inside(e, t.ends)) : [o.at]));
    for (const p of [...(isLine(t) ? t.ends : [t.at]), ...others]) {
      const { needed, dots } = dotAt(after, p);
      if (needed && !dots.length) found.set(key(p), p);
    }
  }
  return [...found.values()];
}

/**
 * The places where things connect to what is there, once `to` has put them somewhere. `gone` is what isn't there then, as
 * it moves along.
 */
export function contacts(there: Wiring, { pieces, to }: { pieces: Iterable<Piece>; to: (p: Point) => Point }, gone: ReadonlySet<Piece>): Point[] {
  const place = (p: Point): Point => to(p).map(tidy) as Point, found = new Map<string, Point>();
  for (const p of pieces)
    for (const was of thingsOf(p)) {
      if (!isLine(was) && !/pin|label/.test(was.kind)) continue;
      const t: Thing = isLine(was) ? { ...was, ends: [place(was.ends[0]), place(was.ends[1])] as [Point, Point] } : { ...was, at: place(was.at) }, mine = isLine(t) ? t.ends : [t.at];
      for (const other of there.touching(t)) {
        if (gone.has(other.from!) || (!isLine(other) && !/pin|label/.test(other.kind))) continue;
        for (const q of [...mine, ...(isLine(other) ? other.ends : [other.at])]) if (on(q, t) && on(q, other)) found.set(key(q), q);
      }
    }
  return [...found.values()];
}

/** The dots that there is no use for once some things are gone. */
export function spare(before: Wiring, gone: ReadonlySet<Piece>): Piece[] {
  const after = new Wiring(), found = new Set<Piece>();
  for (const t of before.things) if (!gone.has(t.from!)) after.add(t);
  for (const t of before.things) {
    if (!gone.has(t.from!)) continue;
    const others = [...before.touching(t)].flatMap((o) => (isLine(o) ? [] : [o.at]));
    for (const p of [...(isLine(t) ? t.ends : [t.at]), ...others]) {
      const { needed, dots } = dotAt(after, p);
      if (!needed) for (const dot of dots) found.add(dot.from!);
    }
  }
  return [...found];
}

/** The point of a way that is closest to another. A slanted wire has nothing on the grid but its ends. */
function nearest(way: Point[], p: Point): Point {
  let best = way[0]!;
  for (let n = 1; n < way.length; n++) {
    const [a, b] = [way[n - 1]!, way[n]!], [x, y] = [b[0] - a[0], b[1] - a[1]];
    const slanted = !level([a, b]) && !upright([a, b]);
    let part = Math.max(0, Math.min(1, ((p[0] - a[0]) * x + (p[1] - a[1]) * y) / (x * x + y * y || 1)));
    if (slanted) part = Math.round(part);
    const q: Point = [tidy(a[0] + part * x), tidy(a[1] + part * y)];
    if (far(p, q) < far(p, best) - UNIT) best = q;
  }
  return best;
}

const level = ([a, b]: readonly [Point, Point]) => Math.abs(a[1] - b[1]) < UNIT / 2;
const upright = ([a, b]: readonly [Point, Point]) => Math.abs(a[0] - b[0]) < UNIT / 2;

/** The corners of a wire between two places: the first way that touches nothing it isn't connected to, and best nothing at all. */
function route(after: Wiring, number: Map<Thing, number>, link: Link, waiting: Set<Link>, change: (line: Line, ends: [Point, Point]) => void, touch: (...p: Point[]) => void): Point[] {
  const { from, to, group, line } = link, slanted = !!line && !level(line.ends) && !upright(line.ends);
  if (meet(from, to)) return [from];
  /** 0 for one that touches nothing, and more for one that joins what it is connected to anyway, that begins over its own symbol, that is slanted, that lies on its own wires, and for a wrong contact. */
  const cost = (way: Point[], without: Line | null = null): number => {
    let worst = 0;
    for (const [end, next] of [[way[0]!, way[1]!], [way.at(-1)!, way.at(-2)!]] as const)
      for (const { out } of after.at(end).spots) if (out && (next[0] - end[0]) * out[0] + (next[1] - end[1]) * out[1] < 0) worst = 2;
    for (let n = 1; n < way.length; n++) {
      const part: Line = { from: null, bus: link.bus, ends: [way[n - 1]!, way[n]!] };
      for (const t of after.touching(part, true)) {
        if (t === without || link.labels.includes(t as Spot)) continue;
        // At its ends it has to touch something, and where things were put is for the user to say.
        const own = number.get(t) === group, only = (own ? [from, to] : [to]).some((p) => part.ends.some((e) => meet(e, p)) && (isLine(t) ? t.ends.some((e) => meet(e, p)) || inside(p, t.ends) : meet(t.at, p)));
        if (only && !(isLine(t) && along(part, t))) continue;
        if (!own) return WRONG;
        worst = Math.max(worst, isLine(t) && along(part, t) ? 4 : 1);
      }
      // Those that still have to find their way begin there.
      for (const other of waiting) if (other.group !== group && contact(part, { from: null, at: other.from, kind: "pin" })) return WRONG;
      if (!slanted && !level(part.ends) && !upright(part.ends)) worst = Math.max(worst, 3);
    }
    return worst;
  };
  // One that was slanted can stay so.
  if (slanted || level([from, to]) || upright([from, to])) {
    if (cost([from, to]) === 0) return [from, to];
  }

  // The corner at the other end goes along, if there is nothing else at it.
  const here = after.at(from), [next] = here.ends;
  if (line && next && here.ends.length === 1 && !here.through.length && !here.spots.length && ![...waiting].some((l) => l.line === next || meet(l.from, from))) {
    const end = meet(next.ends[0], from) ? next.ends[1] : next.ends[0];
    const old = [from, line.ends.find((e) => !meet(e, from))!] as const;
    const corner: Point | null = level(old) && upright(next.ends) ? [from[0], to[1]] : upright(old) && level(next.ends) ? [to[0], from[1]] : null;
    if (corner && !meet(corner, end) && !meet(corner, to) && (corner[0] - end[0]) * (from[0] - end[0]) + (corner[1] - end[1]) * (from[1] - end[1]) > 0) {
      const holds = [...after.touching(next)].flatMap((t) => (isLine(t) ? t.ends : [t.at])).filter((p) => inside(p, next.ends));
      if (holds.every((p) => inside(p, [end, corner])) && cost([end, corner], next) === 0 && cost([corner, to]) === 0) {
        change(next, [end, corner]);
        touch(from);
        return [corner, to];
      }
    }
  }

  const ways: Point[][] = [], a = from, b = to, flat = line ? level(line.ends) || !upright(line.ends) : Math.abs(a[0] - b[0]) >= Math.abs(a[1] - b[1]);
  const held = here.spots.some((s) => s.kind === "pin"), corners: Point[][] = [[a, [a[0], b[1]], b], [a, [b[0], a[1]], b]];
  // The one that leaves the thing that moves as the wire did before comes first.
  if (!flat) corners.reverse();
  const turns = (across: 0 | 1): Point[][] => {
    const [p, q] = [a[across], b[across]], least = Math.ceil(Math.min(p, q) / GRID + 1e-6), most = Math.floor(Math.max(p, q) / GRID - 1e-6), middle = (p + q) / 2 / GRID;
    const all = Array.from({ length: Math.max(0, Math.min(most - least + 1, MOST_TURNS)) }, (_, n) => least + n).sort((m, n) => Math.abs(m - middle) - Math.abs(n - middle));
    return all.map((n) => (across === 0 ? [a, [tidy(n * GRID), a[1]], [tidy(n * GRID), b[1]], b] : [a, [a[0], tidy(n * GRID)], [b[0], tidy(n * GRID)], b]));
  };
  const mixed = turns(flat ? 0 : 1);
  ways.push(...(held ? [...mixed, ...corners] : [corners[0]!, ...mixed, corners[1]!]), ...turns(flat ? 1 : 0), [a, b]);
  // Around: out of the way first, and then across.
  for (let n = 1; n <= 12; n++)
    for (const by of [n * GRID * 2, -n * GRID * 2]) {
      const [x, y] = [tidy(a[0] + Math.sign(b[0] - a[0] || 1) * 2 * GRID), tidy(a[1] + by)], [u, v] = [tidy(b[0] + Math.sign(a[0] - b[0] || 1) * 2 * GRID), b[1]];
      ways.push([a, [a[0], tidy(a[1] + by)], [b[0], tidy(a[1] + by)], b], [a, [tidy(a[0] + by), a[1]], [tidy(a[0] + by), b[1]], b], [a, [x, a[1]], [x, y], [b[0], y], b], [a, [x, a[1]], [x, y], [u, y], [u, v], b]);
    }
  const good = ways.map((w) => w.filter((p, n) => !n || !meet(p, w[n - 1]!)));
  let best: Point[] = [a, b], least = WRONG;
  for (const way of good) {
    const own = cost(way);
    if (own < least) [best, least] = [way, own];
    if (!least) break;
  }
  return least < WRONG ? best : (maze(after, number, link, waiting) ?? best);
}

/** How far around the two places a way is looked for, in steps of the grid. */
const MARGIN = 24;
const MOST_STEPS = 40_000;

/** The way through where it is crowded: step by step, with few turns. It crosses other wires, but never turns on them. */
function maze(after: Wiring, number: Map<Thing, number>, { from, to, group }: Link, waiting: Set<Link>): Point[] | null {
  const along = (n: 0 | 1): number[] => {
    const steps = Math.ceil(Math.abs(to[n] - from[n]) / GRID) + 2 * MARGIN, start = Math.min(from[n], from[n] + Math.floor((to[n] - from[n]) / GRID) * GRID) - MARGIN * GRID;
    const all = Array.from({ length: steps }, (_, i) => tidy(start + i * GRID));
    return [...new Set([...all, tidy(to[n]), tidy(from[n])])].sort((a, b) => a - b);
  };
  const xs = along(0), ys = along(1), [end, first] = [to, from].map((p) => [xs.indexOf(tidy(p[0])), ys.indexOf(tidy(p[1]))] as const) as [readonly [number, number], readonly [number, number]];
  if (xs.length * ys.length > MOST_STEPS) return null;
  /** What a place costs, and whether wires run across it. */
  type Place = { cost: number; level: boolean; upright: boolean };
  const places = new Map<number, Place | null>(), others = [...waiting].filter((l) => l.group !== group);
  const look = (x: number, y: number): Place | null => {
    const id = x * ys.length + y, known = places.get(id);
    if (known !== undefined) return known;
    const p: Point = [xs[x]!, ys[y]!], { ends, through, spots } = after.at(p), other = (t: Thing) => number.get(t) !== group;
    const shut = !meet(p, to) && ([...ends, ...spots].some(other) || others.some((l) => meet(l.from, p)));
    const found = shut ? null : { cost: ends.length + through.length + spots.length ? 4 : 1, level: through.some((l) => other(l) && !upright(l.ends)), upright: through.some((l) => other(l) && !level(l.ends)) };
    places.set(id, found);
    return found;
  };
  const TURNS = [[1, 0], [0, 1], [-1, 0], [0, -1]] as const, came = new Map<number, number>(), best = new Map<number, number>(), queue: number[][] = [];
  const state = (x: number, y: number, turn: number) => (x * ys.length + y) * 4 + turn;
  const reach = (cost: number, next: number, last: number) => {
    if ((best.get(next) ?? Infinity) <= cost) return;
    best.set(next, cost);
    came.set(next, last);
    (queue[cost] ??= []).push(next);
  };
  TURNS.forEach((_, turn) => reach(0, state(...first, turn), -1));
  for (let cost = 0; cost < queue.length; cost++)
    for (const now of queue[cost] ?? []) {
      if (best.get(now) !== cost) continue;
      const turn = now % 4, x = Math.floor(now / 4 / ys.length), y = Math.floor(now / 4) % ys.length;
      if (x === end[0] && y === end[1]) {
        const way: Point[] = [];
        for (let s = now; s >= 0; s = came.get(s)!) way.push([xs[Math.floor(s / 4 / ys.length)]!, ys[Math.floor(s / 4) % ys.length]!]);
        way.reverse();
        return way.filter((p, n) => !n || n === way.length - 1 || !(level([way[n - 1]!, p]) && level([p, way[n + 1]!])) && !(upright([way[n - 1]!, p]) && upright([p, way[n + 1]!])));
      }
      const start = came.get(now) === -1, here = (start ? null : look(x, y)) ?? { level: false, upright: false };
      TURNS.forEach(([dx, dy], next) => {
        if ((next + 2) % 4 === turn && !start) return;
        if (next !== turn && (here.level || here.upright) && !start) return;
        const [u, v] = [x + dx, y + dy], there = xs[u] !== undefined && ys[v] !== undefined ? look(u, v) : null;
        if (!there || (dx ? there.level || here.level : there.upright || here.upright)) return;
        reach(cost + there.cost + (next === turn || start ? 0 : 5), state(u, v, next), now);
      });
    }
  return null;
}

/** Whether two lines lie on each other, and don't only meet or cross. */
function along(a: Line, b: Line): boolean {
  const shared = [...a.ends.filter((p) => on(p, b)), ...b.ends.filter((p) => on(p, a))];
  return new Set(shared.map(key)).size > 1;
}
