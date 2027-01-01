// How far the things in a drawing reach.
import { lettering } from "./kiviewer/draw.js";
import { rotate } from "./kiviewer/model.js";
import type { Item, Point } from "./types.ts";

export type Box4 = [left: number, top: number, right: number, bottom: number];

/** Lines or an area, with a pen of this radius around them. */
export interface Outline {
  points: Point[];
  area: boolean;
  pen: number;
}

/** Half the arms of a cross that says that nothing is connected. */
export const CROSS = 0.61;

const corners = (x: number, y: number, w: number, h: number): Point[] => [[x - w / 2, y - h / 2], [x + w / 2, y - h / 2], [x + w / 2, y + h / 2], [x - w / 2, y + h / 2]];

export function outlines(i: Item): Outline[] {
  const own = (points: Point[], area = true, pen = 0): Outline => ({
    points: points.map(([x, y]) => {
      const [u, v] = rotate([i.mirror ? -x : x, y], i.angle ?? 0) as Point;
      return [i.x + u, i.y + v];
    }),
    area,
    pen,
  });
  if (i.picture) return [own(corners(0, 0, i.wide!, i.high!))];
  if (i.noConnect) return [own([[0, 0]], false, CROSS)];
  if (i.str !== undefined) {
    const box = lettering(i)?.box;
    return [own(box ? corners(box.x, box.y, box.w, box.h) : corners(0, 0, i.str.length * i.size! * 0.72, i.size! * 1.3))];
  }
  if (i.shapes) return i.shapes.map((s) => own(s));
  if (i.w) {
    const [x, y] = i.shift ?? [0, 0], r = Math.min(i.w, i.h!) / 2;
    if (!i.round) return [own(corners(x, y, i.w, i.h!))];
    return [own([[x - i.w / 2 + r, y - i.h! / 2 + r], [x + i.w / 2 - r, y + i.h! / 2 - r]], false, r)];
  }
  return i.points?.length ? [{ points: i.points, area: !!i.fill, pen: (i.width ?? 0) / 2 }] : [];
}

export function reach(all: Outline[]): Box4 {
  const box: Box4 = [Infinity, Infinity, -Infinity, -Infinity];
  for (const { points, pen } of all)
    for (const [x, y] of points) {
      if (x - pen < box[0]) box[0] = x - pen;
      if (y - pen < box[1]) box[1] = y - pen;
      if (x + pen > box[2]) box[2] = x + pen;
      if (y + pen > box[3]) box[3] = y + pen;
    }
  return box;
}

export function inside(points: Point[], [x, y]: Point): boolean {
  let odd = false;
  for (let i = 0, j = points.length - 1; i < points.length; j = i++) {
    const [a, b] = points[i]!, [c, d] = points[j]!;
    if (b > y !== d > y && x < ((c - a) * (y - b)) / (d - b) + a) odd = !odd;
  }
  return odd;
}

/** Whether a line goes through a box, or begins or ends in it. */
export function crosses(points: Point[], [left, top, right, bottom]: Box4): boolean {
  if (points.length === 1) return crosses([points[0]!, points[0]!], [left, top, right, bottom]);
  for (let n = 1; n < points.length; n++) {
    const [[x, y], [u, v]] = [points[n - 1]!, points[n]!], [dx, dy] = [u - x, v - y];
    let [from, to] = [0, 1];
    // The part of the line that is between each pair of sides.
    for (const [way, room] of [[-dx, x - left], [dx, right - x], [-dy, y - top], [dy, bottom - y]] as const) {
      if (way === 0) {
        if (room < 0) to = -1;
      } else if (way < 0) from = Math.max(from, room / way);
      else to = Math.min(to, room / way);
    }
    if (from <= to) return true;
  }
  return false;
}

export const within = (a: Box4, b: Box4) => a[0] >= b[0] && a[1] >= b[1] && a[2] <= b[2] && a[3] <= b[3];

export function touches({ points, area, pen }: Outline, [left, top, right, bottom]: Box4): boolean {
  return crosses(area ? [...points, points[0]!] : points, [left - pen, top - pen, right + pen, bottom + pen]) || (area && inside(points, [(left + right) / 2, (top + bottom) / 2]));
}
