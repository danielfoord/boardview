// Which part comes next when a symbol is placed.
import assert from "node:assert/strict";
import { test } from "node:test";
import { beginning, Series, type Some, type What } from "./placing.ts";
import type { Piece } from "./types.ts";
import type { Unit } from "./unplaced.ts";

const BUF = "lamp:BUF2";
const unit = (ref: string, unit: number, more: Partial<Unit> = {}): Unit => ({ ref, unit, name: "", of: 3, symbol: BUF, footprint: "lamp:SO-6", ...more });
const placed = (ref: string) => [{ ref } as Piece];

/** `text` of a unit is what it is called. */
function series(what: What, missing: Unit[]) {
  const changes: Promise<Some>[] = [], parts = { missing: () => missing, textOf: async (u: Unit) => `${u.ref} ${u.unit}`, change: (to: Promise<Some>) => void changes.push(to) };
  return { series: new Series(what, parts), changes, is: (now: Unit[]) => void (missing = now) };
}
const names = (some: Some | null) => some?.choices?.all.map(([, name]) => name) ?? null;

test("a part of one unit is placed again and again", async () => {
  const { series: s } = series({ text: "R" }, [unit("U1", 3)]);
  for (const some of [await s.first(), await s.next(placed("R1")), await s.next(placed("R2"))]) assert.deepEqual([some!.text, some!.choices], ["R", null]);
});

test("the unit that is missing comes first, then the others of a new part, and then a new part again", async () => {
  const { series: s, is } = series({ text: "new", symbol: BUF }, [unit("U1", 3)]);
  const first = await s.first();
  assert.deepEqual([first.text, names(first), first.choices!.chosen], ["U1 3", ["U1C", "A new part"], "U1 3"]);
  is([]);
  const second = await s.next(placed("U1"));
  assert.deepEqual([second!.text, second!.choices], ["new", null], "there is nothing to choose");
  is([unit("U2", 2), unit("U2", 3)]);
  const third = await s.next(placed("U2"));
  assert.deepEqual([third!.text, names(third)], ["U2 2", ["U2B", "U2C", "A new part"]]);
});

test("the units of the part that was placed last come before those of another one", async () => {
  const { series: s } = series({ text: "new", symbol: BUF }, [unit("U1", 3), unit("U2", 2), unit("U2", 3)]);
  assert.equal((await s.next(placed("U2")))!.text, "U2 2");
  assert.equal((await s.next(placed("R7")))!.text, "U1 3");
});

test("another one can be chosen, and that is looked up when it is", async () => {
  const { series: s, changes } = series({ text: "new", symbol: BUF }, [unit("U1", 3), unit("U2", 2, { name: "Supply" })]);
  const first = await s.first();
  assert.deepEqual(names(first), ["U1C", "U2B, Supply", "A new part"]);
  for (const value of ["U2 2", "new", "U9 1"]) first.choices!.choose(value);
  const all = await Promise.all(changes);
  // One that is gone meanwhile is a new part.
  assert.deepEqual(all.map((a) => [a.text, a.choices!.chosen]), [["U2 2", "U2 2"], ["new", "new"], ["new", "new"]]);
});

test("units of a part that is there are placed until none is missing", async () => {
  const { series: s, is } = series({ text: "", symbol: BUF }, [unit("U1", 2), unit("U1", 3)]);
  const first = await s.first(unit("U1", 3));
  assert.deepEqual([first.text, names(first)], ["U1 3", ["U1B", "U1C"]], "without a new part");
  is([unit("U1", 2)]);
  const second = await s.next(placed("U1"));
  assert.deepEqual([second!.text, second!.choices], ["U1 2", null]);
  is([]);
  assert.equal(await s.next(placed("U1")), null);
});

test("units of other symbols don't count, and a new part can be asked for", async () => {
  const { series: s } = series({ text: "new", symbol: BUF, name: "VLAMP" }, [unit("U7", 2, { symbol: "other:X" }), unit("U1", 3)]);
  const some = await s.first(null);
  assert.deepEqual([some.text, some.name, names(some), some.choices!.chosen], ["new", "VLAMP", ["U1C", "A new part"], "new"]);
});

test("with a footprint chosen by hand, a unit of a part with another one isn't the first", () => {
  const missing = [unit("U1", 3)];
  assert.deepEqual([beginning(missing, BUF), beginning(missing, BUF, "lamp:SO-6"), beginning(missing, BUF, "lamp:DIP-6"), beginning([], BUF, "lamp:DIP-6")], [undefined, undefined, null, undefined]);
});
