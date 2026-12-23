// The lines, arrows and text of a dimension. The file has what is measured and how it looks; where everything goes
// follows from that, as in KiCad.
import { linesOf, textWidth } from "./kiviewer/stroke-font.js";
import { rad } from "./kiviewer/model.js";
import type { Item, Point } from "./types.ts";

export interface Dimension {
  kind: "aligned" | "orthogonal" | "leader" | "radial" | "center";
  start: Point;
  end: Point;
  /** From what is measured to the line with the arrows. The sign says on which side. */
  height: number;
  /** An orthogonal one measures up and down, not across. */
  upright: boolean;
  /** From the arrow of a radial one to where its line turns. */
  leader: number;
  prefix: string;
  suffix: string;
  units: "in" | "mils" | "mm";
  /** Nothing, " mm" or " (mm)". */
  unitsFormat: number;
  precision: number;
  /** Written in place of what is measured. */
  override?: string;
  noZeroes: boolean;
  thickness: number;
  arrow: number;
  inward: boolean;
  /** 0: beside the line, 1: in it, 2: anywhere. */
  position: number;
  extension: number;
  offset: number;
  aligned: boolean;
  /** Around the text of a leader. 1: a box, 2: a circle. */
  frame: number;
}

const ARROW = 27.5 * rad;
const PER_MM = { in: 1 / 25.4, mils: 1000 / 25.4, mm: 1 };

const plus = ([x, y]: Point, [u, v]: Point, by = 1): Point => [x + u * by, y + v * by];
const minus = ([x, y]: Point, [u, v]: Point): Point => [x - u, y - v];
/** Keeps the direction. */
const resize = ([x, y]: Point, length: number): Point => {
  const is = Math.hypot(x, y);
  return is ? [(x / is) * length, (y / is) * length] : [0, 0];
};
/** Clockwise on the screen, in degrees from 0 to 360. */
const turn = ([x, y]: Point) => ((Math.atan2(y, x) / rad) % 360 + 360) % 360;

/** What a dimension says. */
export function dimensionText(d: Dimension): string {
  const [dx, dy] = minus(d.end, d.start);
  const size = d.kind === "orthogonal" ? Math.abs(d.upright ? dy : dx) : Math.hypot(dx, dy);
  // From 6 on, the digits depend on the unit.
  const digits = d.precision < 6 ? d.precision : d.units === "mm" ? d.precision - 5 : d.units === "in" ? d.precision - 4 : Math.max(0, d.precision - 7);
  let text = d.override ?? ((Math.round(size * 1e6) / 1e6) * PER_MM[d.units]).toFixed(Math.max(0, Math.min(digits, 20)));
  if (d.override === undefined && d.noZeroes && text.includes(".")) text = text.replace(/\.?0+$/, "");
  const unit = ["", ` ${d.units}`, ` (${d.units})`][d.unitsFormat] ?? "";
  return d.prefix + text + unit + d.suffix;
}

/** The box around text that KiCad keeps free, larger by `more`. */
function around(text: Item, more: Point): { middle: Point; w: number; h: number; corners: Point[] } {
  const size = text.size!, wide = text.wide ?? size, pen = text.pen!, lines = linesOf(text.str!);
  const high = size + 3 * pen, lean = text.italic ? size / 8 : 0;
  const w = Math.abs(textWidth(text) - 0.2 * wide) + 3 * pen;
  const h = high * 1.17 + (lines.length - 1) * 1.61 * size + (/~\{/.test(lines[0]!) ? high / 6 : 0);
  const side = text.mirror ? ({ left: "right", right: "left" }[text.align!] ?? text.align) : text.align;
  const x = text.x + (side === "left" ? 0 : side === "right" ? lean - w : (lean - w) / 2) + w / 2;
  const y = text.y + (text.valign === "top" ? h / 2 - high * 0.17 : text.valign === "bottom" ? high * 0.17 - h / 2 : 0);
  const a = w / 2 + more[0], b = h / 2 + more[1], c = Math.cos((text.angle ?? 0) * rad), s = Math.sin((text.angle ?? 0) * rad);
  const corners = [[-a, -b], [-a, b], [a, b], [a, -b]].map(([u, v]): Point => [x + u! * c - v! * s, y + u! * s + v! * c]);
  return { middle: [x, y], w: 2 * a, h: 2 * b, corners };
}

const cross = ([x, y]: Point, [u, v]: Point) => x * v - y * u;
const inside = (box: Point[], p: Point) => {
  const sides = box.map((a, i) => cross(minus(box[(i + 1) % box.length]!, a), minus(p, a)));
  return sides.every((s) => s >= 0) || sides.every((s) => s <= 0);
};
/** From a towards b, up to the box. Nothing if it starts in there. */
function upTo(box: Point[], a: Point, b: Point): Point | null {
  if (inside(box, a)) return null;
  const way = minus(b, a);
  let least = 1;
  box.forEach((p, i) => {
    const side = minus(box[(i + 1) % box.length]!, p), det = cross(way, side);
    if (Math.abs(det) < 1e-12) return;
    const t = cross(minus(p, a), side) / det, u = cross(minus(p, a), way) / det;
    if (t >= 0 && u >= 0 && u <= 1) least = Math.min(least, t);
  });
  return plus(a, way, least);
}
function upToCircle([x, y]: Point, r: number, a: Point, b: Point): Point | null {
  const way = minus(b, a), from = minus(a, [x, y]), k = way[0] ** 2 + way[1] ** 2;
  const half = from[0] * way[0] + from[1] * way[1], c = from[0] ** 2 + from[1] ** 2 - r * r, root = half * half - k * c;
  if (c <= 0) return null;
  const t = k && root >= 0 ? (-half - Math.sqrt(root)) / k : 1;
  return t >= 0 && t <= 1 ? plus(a, way, t) : b;
}

/** `text` has the look of the text and, if it can be anywhere, its place. */
export function dimension(d: Dimension, text: Item): { lines: Point[][]; text: Item | null } {
  const lines: Point[][] = [], { start, end } = d;
  const arrow = (at: Point, way: Point, tail = 0) => {
    const angle = Math.atan2(way[1], way[0]);
    if (tail) lines.push([at, plus(at, resize(way, tail))]);
    for (const a of [angle - ARROW, angle + ARROW]) lines.push([at, plus(at, [Math.cos(a), Math.sin(a)], d.arrow)]);
  };
  /** The line without the part behind the text. */
  const open = (box: Point[], a: Point, b: Point) => {
    const first = upTo(box, a, b), last = upTo(box, b, a);
    const whole = first && last && Math.hypot(...minus(first, b)) < 1e-9 && Math.hypot(...minus(last, a)) < 1e-9;
    if (first) lines.push([a, first]);
    if (last && !whole) lines.push([last, b]);
  };
  const readable = (angle: number) => (angle >= 90 && angle < 270 ? angle - 180 : angle >= 270 ? angle - 360 : angle);

  if (d.kind === "center") {
    const arm = minus(end, start);
    for (const a of [arm, [-arm[1], arm[0]] as Point]) lines.push([minus(start, a), plus(start, a)]);
    return { lines, text: null };
  }
  text = { ...text, str: dimensionText(d) };
  const pen = text.pen!, wide = text.wide ?? text.size!;

  if (d.kind === "leader") {
    const box = around(text, [wide / 2, 2 * pen]), way = minus(end, start), r = box.w / 2 - pen / 2, circle = d.frame === 2;
    const to = (a: Point, b: Point) => (circle ? upToCircle(box.middle, r, a, b) : upTo(box.corners, a, b));
    const from = plus(start, resize(way, d.offset)), first = to(start, end) ?? end, second = to(end, [text.x, text.y]);
    lines.push([from, first]);
    arrow(from, way);
    if (text.str && d.frame === 1) lines.push([...box.corners, box.corners[0]!]);
    if (text.str && circle) lines.push(Array.from({ length: 73 }, (_, i) => plus(box.middle, [Math.cos(i * 5 * rad), Math.sin(i * 5 * rad)], r)));
    if (second && Math.hypot(...minus(first, end)) < 1e-9) lines.push([end, second]);
  } else if (d.kind === "radial") {
    for (const a of [[0, d.arrow], [d.arrow, 0]] as Point[]) lines.push([minus(start, a), plus(start, a)]);
    const way = minus(end, start), knee = plus(end, resize(way, d.leader));
    if (d.aligned) text.angle = Math.round(readable(turn(minus([text.x, text.y], knee))));
    const { corners } = around(text, [wide / 2, pen]);
    open(corners, end, knee);
    open(corners, knee, [text.x, text.y]);
    arrow(end, way);
  } else {
    const across = minus(end, start), level = d.kind === "orthogonal";
    const out: Point = level ? (d.upright ? [d.height, 0] : [0, d.height]) : d.height > 0 ? [-across[1], across[0]] : [across[1], -across[0]];
    const long = Math.abs(d.height) - d.offset + d.extension;
    const extend = (from: Point, way: Point, length: number) => lines.push([from, plus(from, resize(way, length))]);
    extend(plus(start, resize(out, d.offset)), out, long);
    const a = plus(start, resize(out, Math.abs(d.height)));
    let b = plus(end, resize(out, Math.abs(d.height)));
    if (level) {
      b = d.upright ? [a[0], end[1]] : [end[0], a[1]];
      const back = minus(end, b);
      extend(minus(b, resize(back, d.extension)), back, Math.hypot(...back) - d.offset + d.extension);
    } else extend(plus(end, resize(out, d.offset)), out, long);
    const bar = minus(b, a), centre = plus(a, bar, 0.5);
    if (d.position === 0) {
      // Above the line, or left of an upright one.
      const up: Point = Math.abs(bar[0]) < 1e-6 ? [-1, 0] : bar[0] < 0 ? [-bar[1], bar[0]] : [bar[1], -bar[0]];
      [text.x, text.y] = plus(centre, resize(up, pen + text.size!));
    } else if (d.position === 1) [text.x, text.y] = centre;
    if (d.aligned) text.angle = readable(turn(bar));
    open(around(text, [wide / 2, level ? pen : -pen]).corners, a, b);
    const back: Point = [-bar[0], -bar[1]], tail = d.inward ? 2 * d.arrow : 0;
    arrow(a, d.inward ? back : bar, tail);
    arrow(b, d.inward ? bar : back, tail);
  }
  return { lines, text: text.str ? text : null };
}
