import assert from "node:assert/strict";
import { test } from "node:test";
import type { Doc, Part } from "./types.ts";
import { nameOf, offered, partName, unplaced } from "./unplaced.ts";

const UNITS: [number, string][] = [[1, ""], [2, ""], [3, "Supply"]];
const part = (ref: string, unit: number, more: Partial<Part> = {}) => ({ ref, unit, units: UNITS, symbol: "lamp:BUF2", footprint: "SO-8", ...more }) as Part;
const sheet = (...parts: Part[]) => ({ parts }) as unknown as Doc;

test("units that no sheet has are listed by their part", () => {
  const all = unplaced([sheet(part("U10", 1), part("U2", 1), part("R1", 1, { units: [[1, ""]] })), sheet(part("U2", 3), part("U3", 1), part("U3", 2), part("U3", 3), part("U?", 1))]);
  assert.deepEqual(all.map(nameOf), ["U2B", "U10B", "U10C"]);
  assert.deepEqual(all[2], { ref: "U10", unit: 3, name: "Supply", of: 3, symbol: "lamp:BUF2", footprint: "SO-8" });
});

test("what is placed next belongs to the part that was begun", () => {
  const all = unplaced([sheet(part("U1", 1), part("U2", 1), part("U3", 1, { symbol: "lamp:AND4" }))]);
  const next = (symbol: string, last?: string) => { const u = offered(all, symbol, last); return u && nameOf(u); };
  assert.deepEqual([next("lamp:BUF2"), next("lamp:BUF2", "U2"), next("lamp:AND4", "U2"), next("lamp:R")], ["U1B", "U2B", "U3B", null]);
});

test("a part says its unit if it has several", () => {
  assert.deepEqual([partName(part("U1", 2)), partName(part("R1", 1, { units: [[1, ""]] })), partName(part("R2", 1, { units: undefined }))], ["U1B", "R1", "R2"]);
});
