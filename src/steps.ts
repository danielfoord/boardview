// How things are moved, turned and mirrored. The library in Rust does the same to the files.
import type { Point } from "./types.ts";

/** One after the other. Lengths are in millimetres, and angles in degrees, against the clock. */
export type Step =
  | { move: Point }
  | { turn: { about: Point; by: number } }
  /** Left becomes right, or with `down` top becomes bottom. On a board it goes to the other side with that. */
  | { mirror: { about: Point; down: boolean } };

export type Matrix = [a: number, b: number, c: number, d: number, e: number, f: number];

/** KiCad keeps six decimals. */
export const tidy = (v: number) => Math.round(v * 1e6) / 1e6 + 0;

function matrix(step: Step): Matrix {
  if ("move" in step) return [1, 0, 0, 1, ...step.move];
  if ("mirror" in step) {
    const { about: [x, y], down } = step.mirror;
    return down ? [1, 0, 0, -1, 0, 2 * y] : [-1, 0, 0, 1, 2 * x, 0];
  }
  const { about: [x, y], by } = step.turn, quarters = by / 90;
  const [cos, sin] = Number.isInteger(quarters) ? [[1, 0], [0, 1], [-1, 0], [0, -1]][((quarters % 4) + 4) % 4]! as Point : [Math.cos((by * Math.PI) / 180), Math.sin((by * Math.PI) / 180)];
  return [cos, -sin, sin, cos, x - x * cos - y * sin, y + x * sin - y * cos];
}

export const matrixOf = (steps: readonly Step[]): Matrix =>
  steps.map(matrix).reduce(([a, b, c, d, e, f], [g, h, i, j, k, l]): Matrix => [g * a + i * b, h * a + j * b, g * c + i * d, h * c + j * d, g * e + i * f + k, h * e + j * f + l], [1, 0, 0, 1, 0, 0]);

/** Where a point goes. */
export function through(steps: readonly Step[]): (p: Point) => Point {
  const [a, b, c, d, e, f] = matrixOf(steps);
  return ([x, y]) => [tidy(a * x + c * y + e), tidy(b * x + d * y + f)];
}

/** The same turns and mirrors for something that is `by` away. */
export const elsewhere = (steps: readonly Step[], by: Point): Step[] =>
  steps.map((s) => {
    const there = ([x, y]: Point): Point => [tidy(x + by[0]), tidy(y + by[1])];
    return "turn" in s ? { turn: { ...s.turn, about: there(s.turn.about) } } : "mirror" in s ? { mirror: { ...s.mirror, about: there(s.mirror.about) } } : s;
  });
