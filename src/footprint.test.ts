import assert from "node:assert/strict";
import { test } from "node:test";
import { apart, canJoin, copied, joined, linesOf, made, type Mark, mirrored, modelPath, nextPad, type Pattern, rangeOf, renamed, sidesOf, withSides, withType } from "./footprint.ts";
import { at, boxOf } from "./shapes.ts";
import type { Point } from "./types.ts";

const pad = (number: string, x: number, y: number, more: Partial<Mark> = {}) => made("pad", [[x, y]], "F.Cu", { number, does: "smd", shape: "rect", sizes: [2, 1], layers: ["F.Cu", "F.Mask", "F.Paste"], text: "(pad)", ...more });
const draft = (...items: Mark[]): Pattern => ({
  name: "X", about: "", tags: "", mount: "smd", flags: [], jumpers: false, ties: [], mask: null, paste: null, pasteRatio: null, clearance: null, zone: null, fields: [made("property", [[0, 2]], "F.Fab", { name: "Value", said: "X" })], items, models: [], rest: [], text: "",
});
const box = (m: Mark) => boxOf([m], linesOf)!.map((v) => Math.round(v * 1e4) / 1e4 + 0);

test("a pad covers what it does in KiCad, with its angle and beside its hole", () => {
  assert.deepEqual(box(pad("1", 10, 5)), [9, 4.5, 11, 5.5]);
  assert.deepEqual(box(pad("1", 10, 5, { angle: 90, beside: [0.5, 0] })), [9.5, 3.5, 10.5, 5.5]);
  assert.deepEqual(box(pad("1", 0, 0, { shape: "circle" })), [-1, -1, 1, 1]);
  assert.deepEqual(box(pad("1", 0, 0, { shape: "trapezoid", slant: [0.4, 0] })), [-1, -0.7, 1, 0.7]);
  const cut = linesOf(pad("1", 0, 0, { shape: "roundrect", chamfer: 0.5, cut: ["top_left"] }))[0]!.points;
  assert.ok(cut.some(([x, y]) => x === -0.5 && y === -0.5) && !cut.some(([x, y]) => x === -1 && y === -0.5));
  assert.equal(at(new Map([["big", pad("2", 0, 0, { sizes: [4, 4] })], ["small", pad("1", 0, 0)]]), [0.3, 0.1], 0.05, linesOf), "small");
});

test("a pad is mirrored with its corners and with what isn't in its middle", () => {
  const one = pad("1", 3, 1, { angle: 30, beside: [0.5, 0.2], shape: "roundrect", chamfer: 0.3, cut: ["top_left"] }), sorted = (m: Mark, k: number) => linesOf(m)[0]!.points.map((p): Point => [Math.round((k ? p[0] : -p[0]) * 1e3) / 1e3 + 0, Math.round((k ? -p[1] : p[1]) * 1e3) / 1e3 + 0]).sort();
  for (const down of [false, true]) {
    const other = mirrored(one, [0, 0], down), same = linesOf(other)[0]!.points.map((p): Point => [Math.round(p[0] * 1e3) / 1e3 + 0, Math.round(p[1] * 1e3) / 1e3 + 0]).sort();
    assert.deepEqual(same, sorted(one, down ? 1 : 0));
    assert.deepEqual(mirrored(other, [0, 0], down), one);
  }
});

test("the next pad is like the last one, and copies get numbers of their own", () => {
  const d = draft(pad("1", 0, 0), pad("2", 0, 1, { sizes: [3, 1] }), pad("", 0, 0, { layers: ["F.Paste"] }));
  const next = nextPad(d, [0, 2]);
  assert.deepEqual([next.number, next.sizes, next.text], ["3", [3, 1], ""]);
  assert.deepEqual([nextPad(draft(), [0, 0]).number, nextPad({ ...draft(), mount: "through_hole" }, [0, 0]).does], ["1", "thru_hole"]);
  assert.deepEqual(copied(d, d.items, [1, 1]).map((m) => [m.number, m.points[0], m.text]), [["3", [1, 1], ""], ["4", [1, 2], ""], ["", [1, 1], ""]]);
});

test("the layers of a pad are the sides that it has copper, solder mask and paste on", () => {
  const one = pad("1", 0, 0, { layers: ["F.Cu", "F.Mask", "F.Paste", "F.Adhes"] });
  assert.deepEqual([sidesOf(one, "Cu"), sidesOf(pad("1", 0, 0, { layers: ["*.Cu"] }), "Cu"), sidesOf(pad("1", 0, 0, { layers: ["*.Cu"] }), "Mask")], ["F", "*", ""]);
  assert.deepEqual(withSides(withSides(one, "Cu", "*"), "Paste", "").layers, ["*.Cu", "F.Mask", "F.Adhes"]);
  const hole = withType(one, "thru_hole");
  assert.deepEqual([hole.hole, hole.layers], [[0.5, 0.5], ["*.Cu", "*.Mask"]]);
  assert.deepEqual([withType(hole, "np_thru_hole").number, withType(hole, "smd").hole], ["", [0, 0]]);
});

test("shapes are made into a pad and taken out of it again where they are", () => {
  const ell = made("polygon", [[10, 0], [14, 0], [14, 1], [11, 1], [11, 4], [10, 4]], "F.Cu"), round = made("circle", [[12, 3]], "F.Cu", { radius: 0.5, fill: "yes" });
  assert.deepEqual([canJoin([ell, round]), canJoin([pad("1", 0, 0)]), canJoin([pad("1", 0, 0), pad("2", 0, 0)]), canJoin([made("text", [[0, 0]], "F.Fab")])], [true, false, false, false]);
  const alone = joined([ell, round], "7");
  assert.deepEqual([alone.number, alone.shape, alone.anchor], ["7", "custom", "circle"]);
  // Where tracks end is on copper, not in the corner that is open.
  assert.ok(alone.points[0]![0] > 10 && alone.points[0]![0] < 11, String(alone.points[0]));
  assert.deepEqual(box(alone), [10, 0, 14, 4]);
  assert.deepEqual(apart(alone).slice(1).map((m) => [m.kind, m.points]), [["polygon", ell.points], ["circle", [[12, 3]]]]);
  const turned = joined([pad("1", 10.5, 0.5, { angle: 30, sizes: [1, 1] }), ell, made("rectangle", [[10, 4], [11, 5]], "F.Cu")], "");
  assert.deepEqual([turned.anchor, turned.parts.map((p) => p.kind), box(turned).slice(2)], ["rect", ["polygon", "polygon"], [14, 5]]);
});

test("measurements are read as datasheets have them", () => {
  const all: [string, [number, number] | null][] = [["3", [3, 3]], ["2.9 3.1", [2.9, 3.1]], ["2.9 – 3.1", [2.9, 3.1]], ["2.9-3.1", [2.9, 3.1]], ["2.90 / 3.00 / 3.10", [2.9, 3.1]], ["3.0 ±0.1", [2.9, 3.1]], ["3.0±0.1 mm", [2.9, 3.1]], ["min 0.18 max 0.3", [0.18, 0.3]], ["100 mil", [2.54, 2.54]], ["0.1 +/- 0.01 in", [2.286, 2.794]], ["3,0 3,2", [3, 3.2]], ["", [0, 0]], ["about 3", null], ["1 2 3 4", null]];
  for (const [text, is] of all) assert.deepEqual(rangeOf(text), is, text);
});

test("the value follows the name, and a model is named from the project", () => {
  assert.equal(renamed(draft(), "Y").fields[0]!.said, "Y");
  assert.deepEqual([modelPath("/home/lamp/3d/a.step", "/home/lamp/lamp.kicad_pro"), modelPath("C:\\parts\\a.step", "C:\\lamp\\lamp.kicad_pro")], ["${KIPRJMOD}/3d/a.step", "C:/parts/a.step"]);
});
