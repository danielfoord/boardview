import assert from "node:assert/strict";
import { test } from "node:test";
import { snapped } from "./snap.ts";
import type { Doc, Piece } from "./types.ts";

test("the pointer goes to what is close and shows, and else to the grid", () => {
  const pad = (id: string, x: number, layer: string): Piece => ({ id, kind: "footprint", locked: false, items: [{ layer, x, y: 0.1, w: 1, h: 1 } as never] });
  const pieces = new Map([pad("front", 0.1, "F.Cu"), pad("back", 10.1, "B.Cu")].map((p) => [p.id, p])), doc = { schematic: false, pieces } as unknown as Doc, grid = { size: 1, origin: [0, 0] as [number, number] };
  const to = (x: number, more = {}, hidden: string[] = [], can?: (p: Piece) => boolean) => snapped(doc, { at: [x, 0.2], reach: 0.5, free: false, ...more }, grid, new Set(hidden), can);
  const is = ({ at, on }: ReturnType<typeof to>) => [at, on?.from.id ?? null];
  assert.deepEqual([is(to(0.3)), is(to(5.3)), is(to(10.3))], [[[0.1, 0.1], "front"], [[5, 0], null], [[10.1, 0.1], "back"]]);
  assert.deepEqual([is(to(10.3, {}, ["B.Cu"])), is(to(0.3, {}, [], (p) => p.id !== "front"))], [[[10, 0], null], [[0, 0], null]], "what is hidden, or moves itself, doesn't count");
  assert.deepEqual(is(to(0.3, { free: true })), [[0.3, 0.2], null]);
});
