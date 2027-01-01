import assert from "node:assert/strict";
import { test } from "node:test";
import { begins, called, chosen, over, partsOf, places, referencesOf, type Row, takable } from "./renew.ts";
import type { Doc, Item, Part } from "./types.ts";

const row = (more: Partial<Row>): Row => ({ symbol: true, name: "lamp:R", ids: [], changes: [], fields: [], looks: false, problem: null, ...more });
const doc = (parts: [string, string][], items: Partial<Item>[] = []) => ({ parts: parts.map(([uuid, ref]) => ({ uuid, ref }) as Part), items, box: { x: 0, y: 0, w: 1, h: 1 } }) as unknown as Doc;

test("the units of a part are updated together, and a sheet that is used twice has two parts for one symbol", () => {
  const names = referencesOf({ sheets: [doc([["a", "U1"], ["b", "U1"], ["c", "R1"]]), doc([["c", "R11"]])], board: doc([["d", "R2"]]) });
  assert.deepEqual(partsOf({ ids: ["c", "b", "a", "x", "y"] }, names), [
    { name: "?", ids: ["x"] },
    { name: "?", ids: ["y"] },
    { name: "R1 and R11", ids: ["c"] },
    { name: "U1", ids: ["b", "a"] },
  ]);
  assert.deepEqual([called(["R1"]), called(["R1", "R2", "R3"]), called(["R1", "R2", "R3", "R4"])], ["R1", "R1, R2 and R3", "4 parts"]);
});

test("what differs is ticked, and of one part only that", () => {
  const rows = [row({ ids: ["a", "b"], changes: ["x"] }), row({ ids: ["c"] }), row({ ids: ["d"], changes: ["x"], problem: "no" })];
  assert.deepEqual([...begins(rows, null)], ["a", "b"]);
  assert.deepEqual([...begins(rows, ["b", "c"])], ["b"]);
});

test("a footprint and its symbol are one part, and a symbol on a sheet that is used twice is two", () => {
  const names = new Map([["s", ["R1", "R2"]], ["f", ["R1"]], ["g", ["R2"]], ["h", ["R10"]]]), rows = [row({ ids: ["s"] }), row({ ids: ["f", "g", "h"], symbol: false })];
  assert.deepEqual([chosen(rows, new Set(["s", "f"]), names), chosen(rows, new Set(["h", "f"]), names), chosen(rows, new Set(), names)], [["R1", "R2"], ["R1", "R10"], []]);
  const supply = [row({ name: "power:GND", ids: ["x", "y"] })];
  assert.deepEqual([chosen(supply, new Set(["x", "y"]), names), places(partsOf(supply[0]!, names)), places(partsOf({ ids: ["x"] }, names)), places(partsOf({ ids: ["x", "f"] }, names))], [["GND"], "2 times", "once", "R1 and 1 more"]);
});

test("only what those that are ticked have changed can be taken from the library", () => {
  const rows = [row({ ids: ["a"], fields: ["Value", "Footprint"] }), row({ ids: ["b"], fields: ["Value"], looks: true }), row({ ids: ["c"], fields: ["Maker"], problem: "no" })];
  assert.deepEqual(takable(rows, new Set(["a", "c"])), { fields: ["Footprint", "Value"], looks: false });
  assert.deepEqual(takable(rows, new Set(["a", "b"])), { fields: ["Footprint", "Value"], looks: true });
  assert.deepEqual(takable(rows, new Set()), { fields: [], looks: false });
});

test("a difference stays in its place, whichever side is shown", () => {
  const line = (x: number): Partial<Item> => ({ layer: "F.SilkS", x: 0, y: 0, points: [[x, 0], [x, 2]], width: 0.1 });
  const three = [doc([], [line(0)]), doc([], [line(4)]), doc([], [line(8)])] as const;
  const inks = (side: "here" | "both" | "there") => over(...three, side).items.map((i) => i.ink);
  assert.deepEqual([inks("here"), inks("both"), inks("there")], [["same", "onlyHere"], ["same", "onlyHere", "onlyThere"], ["same", "onlyThere"]]);
  assert.deepEqual(over(...three, "here").box, over(...three, "there").box);
});
