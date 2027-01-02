// What becomes of a wire that is drawn: the pieces that are new, and the dots. What is connected then is what the drawing
// shows, and nothing else.
import { type Act, cross, removing } from "./acts.ts";
import { copyOf, isLine, type Line, meet, missingDots, type Spot, type Thing, type Wiring, wiringOf } from "./follow.ts";
import type { Doc, Piece, Point } from "./types.ts";

/** How a wire turns: at right angles, also by half of one, or at any. */
export const BENDS = ["square", "slanted", "free"] as const;
export type Bend = (typeof BENDS)[number];

const UNIT = 1e-4;
const tidy = (v: number) => Math.round(v / UNIT) / 1e4 + 0;

/** The way from one place to another, without the first. It begins with the longer side, or with `other` the other way around. */
export function wayTo([x, y]: Point, [u, v]: Point, bend: Bend, other = false): Point[] {
  const [right, down] = [u - x, v - y], [wide, high] = [Math.abs(right), Math.abs(down)];
  if (wide < UNIT && high < UNIT) return [];
  const level = wide >= high !== other, straight = wide < UNIT || high < UNIT;
  if (bend === "free" || straight || (bend === "slanted" && Math.abs(wide - high) < UNIT)) return [[u, v]];
  if (bend === "square") return [level ? [u, y] : [x, v], [u, v]];
  // Straight on for as long as it is farther that way, and then slanted.
  const rest = Math.min(wide, high), slant: Point = [Math.sign(right) * rest, Math.sign(down) * rest];
  return [other ? [x + slant[0], y + slant[1]] : [u - slant[0], v - slant[1]], [u, v]].map((p) => p.map(tidy) as Point);
}

/** The wires and the dots that are new, and what there is no use for any more. */
export interface Drawn {
  lines: Line[];
  dots: Point[];
  removed: Piece[];
  /** How everything is then. */
  after: Wiring;
}

/** The parts of a line that aren't on another one yet. Two on top of each other would look like one. */
function bare(after: Wiring, { bus, ends: [a, b] }: Line): [Point, Point][] {
  const [x, y] = [b[0] - a[0], b[1] - a[1]], length = Math.hypot(x, y), along = (p: Point) => ((p[0] - a[0]) * x + (p[1] - a[1]) * y) / length, beside = (p: Point) => Math.abs((p[0] - a[0]) * y - (p[1] - a[1]) * x) / length;
  const box = [Math.min(a[0], b[0]), Math.min(a[1], b[1]), Math.max(a[0], b[0]), Math.max(a[1], b[1])] as const;
  const taken = [...after.around([...box])].filter((t): t is Line => isLine(t) && t.bus === bus && t.ends.every((e) => beside(e) < UNIT / 2)).map((t) => t.ends.map((e) => ({ at: e, far: along(e) })).sort((p, q) => p.far - q.far) as [{ at: Point; far: number }, { at: Point; far: number }]).sort((p, q) => p[0].far - q[0].far);
  const left: [Point, Point][] = [];
  let from = { at: a, far: 0 };
  for (const [first, last] of taken) {
    if (first.far > length - UNIT / 2) break;
    if (first.far > from.far + UNIT / 2) left.push([from.at, first.at]);
    if (last.far > from.far) from = last;
  }
  if (from.far < length - UNIT / 2) left.push([from.at, b]);
  return left;
}

/** Without corners that are none. */
function corners(way: readonly Point[]): Point[] {
  const found: Point[] = [];
  for (const p of way) {
    if (found.length && meet(found.at(-1)!, p)) continue;
    const [a, b] = found.slice(-2);
    if (a && b) {
      const [x, y, u, v] = [b[0] - a[0], b[1] - a[1], p[0] - b[0], p[1] - b[1]];
      // Only if it goes on the same way. One that comes back has been farther.
      if (Math.abs(x * v - y * u) / Math.hypot(x, y) < UNIT / 2 && x * u + y * v > 0) found.pop();
    }
    found.push(p);
  }
  return found;
}

export function drawn(before: Wiring, way: readonly Point[], bus = false): Drawn {
  const after = copyOf(before), lines: Line[] = [], points = corners(way);
  points.slice(1).forEach((b, n) => {
    for (const ends of bare(after, { from: null, bus, ends: [points[n]!, b] })) lines.push(after.add({ from: null, bus, ends }));
  });
  const dots = missingDots(after, lines);
  for (const at of dots) after.add({ from: null, at, kind: "junction" });
  // What has a wire now isn't left open.
  const removed = new Set<Piece>();
  for (const l of lines) for (const t of after.touching(l)) if (!isLine(t) && t.kind === "cross" && t.from) removed.add(t.from);
  for (const t of [...after.things]) if (t.from && removed.has(t.from)) after.remove(t);
  return { lines, dots, removed: [...removed], after };
}

/** Whether a wire that gets there has arrived: there is something that it is connected to. */
export function arrives(wiring: Wiring, at: Point, bus = false): boolean {
  const { ends, through, spots } = wiring.at(at);
  return [...ends, ...through].some((l) => l.bus === bus) || spots.some((s) => s.kind !== "cross" && (s.bus === undefined || s.bus === bus));
}

const SIDES: readonly (readonly [angle: number, x: number, y: number])[] = [[0, 1, 0], [180, -1, 0], [90, 0, -1], [270, 0, 1]];
/**
 * The direction in which there is nothing yet, in degrees: away from the wire or the pin that ends there, or `across` it, also
 * at its end. Null if nothing is there.
 */
export function freeSide(wiring: Wiring, at: Point, across = false): number | null {
  const { ends, through, spots } = wiring.at(at), to: Point[] = [...ends, ...through].flatMap((l) => l.ends);
  for (const s of spots) if (s.kind === "pin") for (const { points } of s.from?.items ?? []) if (points?.length === 2 && points.some((p) => meet(p, at))) to.push(...points);
  const taken = to.map(([x, y]): Point => [x - at[0], y - at[1]]).filter(([x, y]) => Math.hypot(x, y) > UNIT);
  if (!taken.length) return null;
  const is = ([, x, y]: (typeof SIDES)[number], [u, v]: Point) => x * u + y * v > Math.abs(x * v - y * u), free = SIDES.filter((s) => !taken.some((t) => is(s, t)));
  const opposite = free.find((s) => taken.some(([u, v]) => is(s, [-u, -v])) !== across);
  return (opposite ?? free[0])?.[0] ?? null;
}

/** What a label or a supply calls its net. Of others the name only comes from what they are connected to. */
function nameOf(t: Thing): string | undefined {
  if (isLine(t) || !t.from) return;
  const { kind, ref, items } = t.from;
  if (/^(global_|hierarchical_)?label$/.test(kind)) return items.find((i) => i.str)?.str;
  // A symbol that isn't a part is for a net.
  if (kind === "symbol" && !ref) return items.find((i) => i.net)?.net;
}

/** The names of nets that are one afterwards and weren't before. Empty if all is well. */
export function clash(before: Wiring, after: Wiring): string[] {
  const namesOf = (wiring: Wiring) => {
    const found = new Map<number, Set<string>>();
    for (const [t, n] of wiring.groups()) {
      const name = nameOf(t);
      if (name) found.set(n, (found.get(n) ?? new Set()).add(name));
    }
    return [...found.values()];
  };
  const was = namesOf(before);
  for (const names of namesOf(after)) {
    if (names.size < 2 || was.some((w) => [...names].every((n) => w.has(n)))) continue;
    return [...names].sort();
  }
  return [];
}

/** The pins of a part that nothing is connected to, and that have no mark saying so. */
export function unused(wiring: Wiring, part: Piece): Point[] {
  const open = (t: Thing): t is Spot => !isLine(t) && t.kind === "pin" && t.from === part && [...wiring.touching(t)].length === 0;
  return [...wiring.things].filter(open).map((t) => t.at);
}

/** A click with a no-connect mark: takes away the one that is there, or puts one on a pin. Else it says why not. */
export function crossAt(wiring: Wiring, at: Point): Act[] | string {
  const { ends, through, spots } = wiring.at(at), there = spots.flatMap((s) => (s.kind === "cross" && s.from ? [s.from] : []));
  if (there.length) return removing(there);
  if (!spots.some((s) => s.kind === "pin")) return "A no-connect mark goes on a pin.";
  if (ends.length + through.length || spots.length > 1) return "That pin is connected.";
  return [{ add: { pieces: [cross(at)] } }];
}
/** Marks on all pins of parts that nothing is connected to. */
export function crossesFor(wiring: Wiring, parts: readonly Piece[]): Act[] {
  const open = parts.flatMap((p) => unused(wiring, p));
  return open.length ? [{ add: { pieces: open.map(cross) } }] : [];
}

/** The pins of parts on a sheet that are connected, by wires and by the names of labels and supplies, as "U1.3". */
export function groupsByName(doc: Doc): string[][] {
  const wiring = wiringOf(doc), groups = wiring.groups(), same = new Map<number, number>(), first = new Map<string, number>();
  const root = (n: number): number => (same.has(n) ? root(same.get(n)!) : n);
  for (const [t, n] of groups) {
    const name = nameOf(t);
    if (name === undefined) continue;
    const known = first.get(name);
    if (known === undefined) first.set(name, n);
    else if (root(known) !== root(n)) same.set(root(n), root(known));
  }
  const pins = new Map<number, string[]>();
  for (const { ref, pads } of doc.parts)
    for (const { num, points } of pads) {
      const spot = wiring.at(points![0]!).spots.find((s) => s.kind === "pin" && s.from?.ref === ref), n = spot && groups.get(spot);
      if (n !== undefined) pins.set(root(n), [...(pins.get(root(n)) ?? []), `${ref}.${num}`]);
    }
  return [...pins.values()].map((all) => all.sort()).sort((a, b) => (a[0]! < b[0]! ? -1 : 1));
}
