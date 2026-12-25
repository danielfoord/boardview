import assert from "node:assert/strict";
import { test } from "node:test";
import { factsOf, type JobviewPart } from "./jobview.ts";

const chip: JobviewPart = { key: "chip", name: "Chip", state: "to buy", price: 0.8, pack: 1 };
const said = (...parts: JobviewPart[]) => factsOf({ project: "/work", parts, order: ["WO-001 Solder it", "waiting"] }).filter(([, v]) => v).map((f) => f.join(": "));

test("a known component has its part, price, state and works order", () => {
  assert.deepEqual(said(chip), ["Part: Chip", "Price: £0.80", "State: to buy", "Soldered in: WO-001 Solder it, waiting"]);
  assert.equal(said({ ...chip, price: 4.5, pack: 100 })[1], "Price: £4.50 for 100");
  assert.equal(said({ ...chip, price: 0.0123 })[1], "Price: £0.0123");
  assert.deepEqual(said({ ...chip, price: null, state: null }).slice(1, 3), ["Price: not known", "State: not needed"]);
});

test("an unknown one and one that can be two parts say so", () => {
  assert.deepEqual(said(), ["Part: not on the parts list", "Soldered in: WO-001 Solder it, waiting"]);
  assert.equal(said(chip, { ...chip, name: "Other chip" })[0], "Part: more than one fits: Chip, Other chip");
});
