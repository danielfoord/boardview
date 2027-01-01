import assert from "node:assert/strict";
import test from "node:test";
import { count, steps } from "./array.ts";
import { through } from "./steps.ts";
import type { Point } from "./types.ts";

const near = (a: Point, b: Point) => assert.ok(Math.hypot(a[0] - b[0], a[1] - b[1]) < 1e-5, `${a} isn't ${b}`);

test("rows and columns go to the right and then down", () => {
  const all = steps({ rows: 2, columns: 3, right: 5, down: -2.54 }, [10, 10]).map((s) => through(s)([10, 10]));
  assert.deepEqual(all, [[10, 10], [15, 10], [20, 10], [10, 7.46], [15, 7.46], [20, 7.46]]);
});

test("around a circle they go with the clock, turned with it or not", () => {
  for (const turned of [true, false]) {
    const a = { around: 4, radius: 10, turned }, all = steps(a, [0, 0]).map((s) => through(s));
    assert.equal(count(a), 4);
    for (const [n, at] of ([[0, 0], [10, 10], [0, 20], [-10, 10]] as Point[]).entries()) near(all[n]!([0, 0]), at);
    // What was above the first is farther out, or still above.
    near(all[1]!([0, -1]), turned ? [11, 10] : [10, 9]);
  }
});
