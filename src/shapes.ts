// Things in the editors of symbols and footprints: where they are, and how they are moved, turned and pulled into shape.
import { type Box4, crosses, inside, within } from "./outline.ts";
import type { Point } from "./types.ts";

/** What both editors have in common. Lengths are in millimetres, and y goes down. */
export interface Shape {
  /** rectangle, line, polyline, polygon, circle, arc, bezier, text, text_box, property, pin, pad, zone, or another that is only kept. */
  kind: string;
  /** The corners, or where it is. */
  points: Point[];
  /** In degrees against the clock. */
  angle: number;
  radius: number;
  fill: string;
  /** Of a pin. */
  length: number;
  said: string;
  size: number;
  justify: string;
}

/** A line around something, or along it. */
export interface Line {
  points: Point[];
  closed: boolean;
}

/** KiCad keeps six decimals. */
export const neat = (v: number) => Math.round(v * 1e6) / 1e6 + 0;
const rad = (degrees: number) => (degrees * Math.PI) / 180;
/** Against the clock, with y down. */
export function around([x, y]: Point, [u, v]: Point, degrees: number): Point {
  const [c, s] = [Math.cos(rad(degrees)), Math.sin(rad(degrees))], [dx, dy] = [x - u, y - v];
  return [neat(u + dx * c + dy * s), neat(v - dx * s + dy * c)];
}
const plus = ([x, y]: Point, [u, v]: Point): Point => [neat(x + u), neat(y + v)];
const corners = ([x, y]: Point, [u, v]: Point): Point[] => [[x, y], [u, y], [u, v], [x, v]];

/** Of the circle through three points. Null if they are in a line. */
export function centreOf([a, b]: Point, [c, d]: Point, [e, f]: Point): Point | null {
  const twice = 2 * (a * (d - f) + c * (f - b) + e * (b - d));
  if (Math.abs(twice) < 1e-9) return null;
  const [p, q, r] = [a * a + b * b, c * c + d * d, e * e + f * f];
  return [(p * (d - f) + q * (f - b) + r * (b - d)) / twice + 0, (p * (e - c) + q * (a - e) + r * (c - a)) / twice + 0];
}

const STEPS = 32;
function arc(a: Point, b: Point, c: Point): Point[] {
  const o = centreOf(a, b, c);
  if (!o) return [a, b, c];
  const turn = (p: Point) => Math.atan2(p[1] - o[1], p[0] - o[0]), full = 2 * Math.PI, from = turn(a), to = (v: number) => (((v - from) % full) + full) % full;
  const all = to(turn(c)), way = to(turn(b)) < all ? all : all - full, r = Math.hypot(a[0] - o[0], a[1] - o[1]);
  return Array.from({ length: STEPS + 1 }, (_, n) => [o[0] + r * Math.cos(from + (way * n) / STEPS), o[1] + r * Math.sin(from + (way * n) / STEPS)]);
}
function bezier([a, b, c, d]: Point[]): Point[] {
  return Array.from({ length: STEPS + 1 }, (_, n) => {
    const t = n / STEPS, u = 1 - t, at = (k: 0 | 1) => u ** 3 * a![k] + 3 * u * u * t * b![k] + 3 * u * t * t * c![k] + t ** 3 * d![k];
    return [at(0), at(1)];
  });
}

/** The end of a pin at the body. */
export const pinEnd = ({ points: [at], angle, length }: Shape): Point => around(plus(at!, [length, 0]), at!, angle);

const isText = (kind: string) => kind === "text" || kind === "property";
/** The room of a text, about. */
function room({ points: [at], said, size, justify, angle }: Shape): Point[] {
  const lines = said.split("\n"), w = Math.max(...lines.map((l) => l.length), 1) * size * 0.9, h = lines.length * size * 1.6 - size * 0.3, [x, y] = at!;
  const left = /left/.test(justify) ? 0 : /right/.test(justify) ? -w : -w / 2, top = /top/.test(justify) ? 0 : /bottom/.test(justify) ? -h : -h / 2;
  return corners([x + left, y + top], [x + left + w, y + top + h]).map((p) => around(p, at!, angle));
}

/** What to draw of a thing that is selected, and to measure from. */
export function lines(s: Shape): Line[] {
  const { points } = s, [a, b, c] = points;
  if (!a) return [];
  switch (s.kind) {
    case "pin":
      return [{ points: [a, pinEnd(s)], closed: false }];
    case "rectangle":
    case "text_box":
      return b ? [{ points: corners(a, b), closed: true }] : [];
    case "circle":
      return [{ points: Array.from({ length: STEPS }, (_, n) => [a[0] + s.radius * Math.cos((2 * Math.PI * n) / STEPS), a[1] + s.radius * Math.sin((2 * Math.PI * n) / STEPS)]), closed: true }];
    case "arc":
      return b && c ? [{ points: arc(a, b, c), closed: false }] : [];
    case "bezier":
      return points.length === 4 ? [{ points: bezier(points), closed: false }] : [];
    case "text":
    case "property":
      return [{ points: room(s), closed: true }];
    default:
      return [{ points, closed: s.kind === "polygon" || s.kind === "zone" }];
  }
}

function toLine([x, y]: Point, [a, b]: Point, [c, d]: Point): number {
  const [u, v] = [c - a, d - b], t = u || v ? Math.max(0, Math.min(1, ((x - a) * u + (y - b) * v) / (u * u + v * v))) : 0;
  return Math.hypot(x - a - t * u, y - b - t * v);
}
/** How far a point is from a line that is drawn. */
export const distance = (p: Point, { points, closed }: Line): number =>
  Math.min(...points.map((q, n) => (n ? toLine(p, points[n - 1]!, q) : points.length === 1 ? Math.hypot(p[0] - q[0], p[1] - q[1]) : Infinity)), ...(closed && points.length > 1 ? [toLine(p, points.at(-1)!, points[0]!)] : []));

export function boxOf<S extends Shape>(all: Iterable<S>, of: (s: S) => Line[] = lines): Box4 | null {
  let box: Box4 | null = null;
  for (const s of all)
    for (const { points } of of(s))
      for (const [x, y] of points) box = box ? [Math.min(box[0], x), Math.min(box[1], y), Math.max(box[2], x), Math.max(box[3], y)] : [x, y, x, y];
  return box;
}
const size = ([a, b, c, d]: Box4) => (c - a) * (d - b);

/** The one at a point: a line that is close, or else the smallest that is filled there. The inside of a body doesn't count, so that there is room to begin a box. */
export function at<S extends Shape>(all: ReadonlyMap<string, S>, p: Point, near: number, of: (s: S) => Line[] = lines): string | null {
  let best: string | null = null, least = near, within: [string, number] | null = null;
  for (const [key, s] of all) {
    for (const line of of(s)) {
      // A pin and a pad come before what they are on.
      const far = distance(p, line) * (/^(pin|pad)$/.test(s.kind) ? 0.5 : 1);
      if (far < least || (far === least && best === null)) [best, least] = [key, far];
      if (line.closed && (/^(outline|solid|yes)$/.test(s.fill) || isText(s.kind) || s.kind === "pad") && inside(line.points, p)) {
        const area = size(boxOf([s], of)!) * (s.kind === "pad" || isText(s.kind) ? 1e-6 : 1);
        if (!within || area < within[1]) within = [key, area];
      }
    }
  }
  return best ?? within?.[0] ?? null;
}

/** Those in a box: all of it from left to right, and what it touches from right to left. */
export function inBox<S extends Shape>(all: ReadonlyMap<string, S>, [x, y]: Point, [u, v]: Point, of: (s: S) => Line[] = lines): string[] {
  const box: Box4 = [Math.min(x, u), Math.min(y, v), Math.max(x, u), Math.max(y, v)];
  const is = (s: S) => {
    const own = boxOf([s], of);
    if (!own) return false;
    return u >= x ? within(own, box) : within(own, box) || of(s).some((l) => crosses(l.closed ? [...l.points, l.points[0]!] : l.points, box));
  };
  return [...all].filter(([, s]) => is(s)).map(([key]) => key);
}

export const moved = <S extends Shape>(s: S, by: Point): S => ({ ...s, points: s.points.map((p) => plus(p, by)) });

/** By right angles, against the clock. */
export function turned<S extends Shape>(s: S, about: Point, degrees: number): S {
  const points = s.points.map((p) => around(p, about, degrees));
  // A text that is on its head is hard to read.
  const angle = (((s.angle + degrees) % 360) + 360) % 360;
  return { ...s, points, angle: isText(s.kind) ? angle % 180 : s.kind === "pin" || s.kind === "pad" ? angle : s.angle };
}

/** Left to right, or top to bottom. */
export function mirrored<S extends Shape>(s: S, about: Point, down: boolean): S {
  const points = s.points.map(([x, y]): Point => (down ? [x, neat(2 * about[1] - y)] : [neat(2 * about[0] - x), y]));
  let { angle, justify } = s;
  if (s.kind === "pin" || s.kind === "pad") angle = (((down ? -angle : 180 - angle) % 360) + 360) % 360;
  else if (isText(s.kind)) {
    const words: Record<string, string> = (s.angle % 180 === 0) === down ? { top: "bottom", bottom: "top" } : { left: "right", right: "left" };
    justify = justify.replace(/\w+/g, (w) => words[w] ?? w);
  }
  return { ...s, points, angle, justify };
}

/** Points to pull at. */
export function handles(s: Shape): Point[] {
  const [a, b] = s.points;
  if (!a) return [];
  if (s.kind === "rectangle" || s.kind === "text_box") return b ? corners(a, b) : [];
  if (s.kind === "circle") return [[neat(a[0] + s.radius), a[1]]];
  return /^(line|arc|polyline|polygon|bezier|zone)$/.test(s.kind) ? s.points : [];
}
/** With one of them somewhere else. */
export function pulled<S extends Shape>(s: S, n: number, [x, y]: Point): S {
  const [a, b] = s.points as [Point, Point];
  if (s.kind === "circle") return { ...s, radius: neat(Math.hypot(x - a[0], y - a[1])) };
  if (s.kind === "rectangle" || s.kind === "text_box") {
    const across = n === 0 || n === 3 ? 0 : 1, down = n < 2 ? 0 : 1, points: [Point, Point] = [[...a], [...b]];
    points[across]![0] = x;
    points[down]![1] = y;
    return { ...s, points };
  }
  return { ...s, points: s.points.map((p, k) => (k === n ? [x, y] : p)) };
}

/** An arc from the two ends and a point that it is to go through. */
export const bulge = (a: Point, b: Point, by: Point): Point[] => {
  // From the middle straight out, as far as the point is from the line between the ends.
  const [u, v] = [b[0] - a[0], b[1] - a[1]], long = Math.hypot(u, v), middle: Point = [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2];
  if (!long) return [a, by, b];
  const out = ((by[0] - middle[0]) * -v + (by[1] - middle[1]) * u) / long;
  return [a, [neat(middle[0] - (v / long) * out), neat(middle[1] + (u / long) * out)], b];
};
