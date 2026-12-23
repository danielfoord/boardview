import assert from "node:assert/strict";
import { test } from "node:test";
import { search } from "./search.ts";
import type { Doc } from "./types.ts";

const doc = (parts: [string, string, string?][], nets: string[] = []) =>
  ({ parts: parts.map(([ref, value, maker]) => ({ ref, value, footprint: "lib:0805", properties: maker ? [["Maker", maker]] : [] })), nets }) as unknown as Doc;
const board = doc([["R1", "10k"], ["R10", "330"], ["R2", "10k", "Example"], ["U1", "R-series driver"]], ["GND", "/LED/R1_OUT", "/DIM"]);
const names = (words: string) => search(words, board, [doc([["R1", "10k"], ["J9", "Plug"]])]).map((f) => f.name);

test("a reference comes before what only begins with it, and parts before nets", () => {
  assert.deepEqual(names("r1"), ["R1", "R10", "/LED/R1_OUT"]);
});
test("parts are found by value, field and footprint, each once", () => {
  assert.deepEqual(names("10K"), ["R1", "R2"]);
  assert.deepEqual(names("example"), ["R2"]);
  assert.deepEqual(names("0805 plug"), ["J9"]);
});
test("nets are found by the end of their name too", () => {
  assert.deepEqual(names("dim"), ["/DIM"]);
  assert.deepEqual(names("gnd"), ["GND"]);
});
test("nothing typed or nothing like it gives nothing", () => {
  assert.deepEqual(names("  "), []);
  assert.deepEqual(names("xyz"), []);
});
