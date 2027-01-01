// Several of the same, in rows and columns or around a circle.
import type { Step } from "./steps.ts";
import type { Point } from "./types.ts";

export type Arrangement =
  | { rows: number; columns: number; /** From one to the next. */ right: number; down: number }
  /** `turned` has each one turned with the circle. The first stays where it is, and the circle's centre is below it. */
  | { around: number; radius: number; turned: boolean };

export const MOST = 1000;
export const count = (a: Arrangement): number => ("around" in a ? a.around : a.rows * a.columns);

/** What is done to each one of them, where `first` is the place of the first. */
export function steps(a: Arrangement, first: Point): Step[][] {
  if (!("around" in a)) return Array.from({ length: count(a) }, (_, n) => [{ move: [(n % a.columns) * a.right, Math.floor(n / a.columns) * a.down] }]);
  const centre: Point = [first[0], first[1] + a.radius];
  return Array.from({ length: a.around }, (_, n) => {
    // With the clock, as the numbers of one go.
    const by = (-360 / a.around) * n;
    if (a.turned) return [{ turn: { about: centre, by } }];
    const angle = (by * Math.PI) / 180;
    return [{ move: [-a.radius * Math.sin(angle), a.radius * (1 - Math.cos(angle))] }];
  });
}
