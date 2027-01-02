// What is in a bus, and what was typed for groups of nets.
import assert from "node:assert/strict";
import { test } from "node:test";
import { bundle, busOf, counted, type Goes, groupsFrom, left, looksLikeBus, partsOf, placesOf } from "./buses.ts";
import type { Doc, Piece } from "./types.ts";

const goes = (name: string, pins: Goes["pins"] = [], is_out = false): Goes => ({ name, pins, is_out });

test("a bus is known by a piece of it, by its label and by its name", () => {
  const piece = (id: string, kind: string, net?: string, str?: string): Piece => ({ id, kind, locked: false, items: [{ layer: "", x: 0, y: 0, net, str }] });
  const all = [piece("bus", "bus", "D[0..7]"), piece("on it", "label", "D[0..7]", "D[0..7]"), piece("wire", "wire", "D0"), piece("net", "label", "D0", "D0"), piece("bare", "bus", "Bus 1 · lamp")];
  const doc = { path: "/r", pieces: new Map(all.map((p) => [p.id, p])) } as unknown as Doc, item = (key: string) => [{ type: "item", key }] as const;
  assert.deepEqual(["bus", "on it", "bare"].map((id) => busOf(doc, [...item(id)])), ["bus", "on it", "bare"].map((id) => ({ sheet: "/r", id })));
  assert.deepEqual(["wire", "net"].map((id) => busOf(doc, [...item(id)])), [null, null]);
  assert.deepEqual(busOf(doc, [{ type: "net", key: "D[0..7]" }]), { sheet: "/r", id: "bus" });
  assert.deepEqual([busOf(doc, []), busOf(null, [{ type: "net", key: "D[0..7]" }])], [null, null]);
});

test("names with brackets for how they look are none of a bus", () => {
  assert.deepEqual(["D[0..7]", "USB{DP DM}", "{I2C}", "~{CS[0..1]}", "I2C_{SYS}{SDA SCL}"].map(looksLikeBus), [true, true, true, true, true]);
  assert.deepEqual(["VIN", "~{CS}", "V_{IN}", "A{slash}B", "D[0]", "X^{2}"].map(looksLikeBus), [false, false, false, false, false, false]);
});

test("each net says to which pins it goes, by the numbers of the parts", () => {
  const net = goes("D0", [["U10", "2"], ["U2", "11"], ["U2", "4"]]);
  assert.deepEqual(partsOf(net), [["U2", "4, 11"], ["U10", "2"]]);
  assert.equal(placesOf(net), "U2 4, 11, U10 2");
  assert.equal(placesOf(goes("D1")), "");
});

test("nets are counted, with the first and the last if they are many", () => {
  assert.deepEqual([["D0"], ["SDA", "SCL"], ["A", "B", "C"], ["D0", "D1", "D2", "D3"], ["A{slash}B"]].map(counted), ["1 net, D0", "2 nets, SDA and SCL", "3 nets, A, B and C", "4 nets, D0 to D3", "1 net, A/B"]);
});

test("those that aren't out yet are taken first, held where they are on the bus", () => {
  assert.deepEqual(left({ said: [], members: [goes("D0", [], true), goes("D1"), goes("D2")] }), ["D1", "D2"]);
  assert.deepEqual(bundle("(text)", ["D1", "D2"]), { text: "(text)", name: "2 nets, D1 and D2", faces: "across", grip: [0, 0] });
});

test("groups are typed with spaces or commas, and empty rows are none", () => {
  assert.deepEqual(groupsFrom([[" I2C ", "SDA, SCL"], ["", "  "], ["SPI", "SCK  D[0..1],CS"], ["X", ""]]), [{ name: "I2C", members: ["SDA", "SCL"] }, { name: "SPI", members: ["SCK", "D[0..1]", "CS"] }, { name: "X", members: [] }]);
});
