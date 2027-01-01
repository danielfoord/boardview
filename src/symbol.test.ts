import assert from "node:assert/strict";
import { test } from "node:test";
import { at, bulge, centreOf, handles, inBox, lines, mirrored, moved, pulled, turned } from "./shapes.ts";
import { copied, type Draft, filled, forOneSheet, letterOf, made, nextNumber, nextPin, renamed, rowsOf, sideOf, toSide, unitsOf, withField, withoutUnit, withUnit } from "./symbol.ts";

const body = made("rectangle", [[-5.08, -5.08], [5.08, 5.08]], { fill: "background" });
const pin = (number: string, x: number, y: number, angle = 0, more = {}) => made("pin", [[x, y]], { number, angle, name: `N${number}`, does: "input", ...more });
const draft = (...items: ReturnType<typeof made>[]): Draft => ({
  name: "X", like: null, power: "", demorgan: false, styles: [], numbersHidden: false, namesHidden: false, namesOffset: 0.508, excludeFromSim: false, inBom: true, onBoard: true, inPosFiles: true, jumpers: false,
  fields: [made("property", [[0, -6]], { name: "Reference", said: "U" }), made("property", [[0, 6]], { name: "Value", said: "X" }), made("property", [[0, 0]], { name: "ki_keywords", said: "old" })], units: [], items, first: [], last: [], text: "",
});

test("what is under the pointer is a line that is close, and not the inside of a body", () => {
  const all = new Map([["body", body], ["pin", pin("1", -7.62, 0)], ["text", made("text", [[0, 2]], { said: "ALU" })], ["dot", made("circle", [[3, 3]], { radius: 0.5, fill: "outline" })]]);
  const is = (x: number, y: number) => at(all, [x, y], 0.4);
  assert.deepEqual([is(-6, 0.1), is(-5.1, 3), is(0, -2), is(0.2, 2.1), is(3.1, 3)], ["pin", "body", null, "text", "dot"]);
  // All of it from left to right, and what it touches from right to left.
  assert.deepEqual([inBox(all, [-8, -1], [-2, 1]), inBox(all, [-2, 1], [-8, -1])], [["pin"], ["body", "pin"]]);
});

test("things are turned and mirrored with what belongs to them", () => {
  const p = pin("1", -7.62, 2.54);
  const left = turned(p, [0, 0], 90);
  assert.deepEqual([left.points, left.angle, sideOf(left.angle)], [[[2.54, 7.62]], 90, "bottom"]);
  assert.deepEqual([mirrored(p, [0, 0], false).points, mirrored(p, [0, 0], false).angle], [[[7.62, 2.54]], 180]);
  assert.deepEqual([mirrored(left, [0, 0], true).points, mirrored(left, [0, 0], true).angle], [[[2.54, -7.62]], 270]);
  const text = made("text", [[1, 1]], { said: "A", justify: "left top" });
  assert.deepEqual([mirrored(text, [0, 0], false).justify, mirrored(text, [0, 0], true).justify, turned(turned(text, [0, 0], 90), [0, 0], 90).angle], ["right top", "left bottom", 0]);
});

test("corners, circles and arcs are pulled into shape", () => {
  assert.deepEqual(pulled(body, 1, [10.16, -7.62]).points, [[-5.08, -7.62], [10.16, 5.08]]);
  assert.deepEqual(pulled(body, 3, [0, 1]).points, [[0, -5.08], [5.08, 1]]);
  assert.equal(pulled(made("circle", [[1, 1]], { radius: 1 }), 0, [4, 5]).radius, 5);
  const arc = made("arc", bulge([0, 0], [4, 0], [1, 2]));
  assert.deepEqual([arc.points, centreOf(...(arc.points as [[number, number], [number, number], [number, number]]))], [[[0, 0], [2, 2], [4, 0]], [2, 0]]);
  const drawn = lines(arc)[0]!.points;
  assert.ok(drawn.every(([, y]) => y > -1e-9) && Math.abs(Math.max(...drawn.map((p) => p[1])) - 2) < 1e-9);
  assert.equal(handles(arc).length, 3);
});

test("a new pin goes on from the last one", () => {
  const pins = [pin("1", 0, 0), pin("2", 0, 2.54, 180, { does: "output" })];
  const next = nextPin(pins, [0, 5.08], 1, 1);
  assert.deepEqual([next.number, next.angle, next.does, next.name], ["3", 180, "output", ""]);
  assert.deepEqual([nextNumber([]), nextNumber([pin("A9", 0, 0), pin("B2", 0, 0), pin("B7", 0, 0), pin("B3", 0, 0)]), nextNumber([pin("EP", 0, 0)])], ["1", "B8", ""]);
  assert.deepEqual(copied(draft(...pins), pins, [2.54, 0]).map((p) => [p.number, p.points[0]![0]]), [["3", 2.54], ["4", 2.54]]);
});

test("a pin goes to another side below those that are there", () => {
  const mine = pin("1", -7.62, 0), all = [body, mine, pin("2", 7.62, -2.54, 180)];
  assert.deepEqual([toSide(mine, "right", all).points[0], toSide(mine, "right", all).angle], [[7.62, 0], 180]);
  assert.deepEqual([toSide(mine, "top", all).points[0], toSide(mine, "top", all).angle], [[-2.54, -7.62], 270]);
  assert.equal(toSide(mine, "left", all).points[0], mine.points[0]);
});

test("units are added and taken out", () => {
  const two = withUnit(draft(body, pin("1", -7.62, 0), pin("2", 7.62, 0, 180)));
  assert.deepEqual([unitsOf(two), two.items.filter((i) => i.unit === 2).map((i) => i.number)], [2, ["", "3", "4"]]);
  const one = withoutUnit(two, 1);
  assert.deepEqual([unitsOf(one), one.items.map((i) => i.number)], [1, ["", "3", "4"]]);
  assert.deepEqual([1, 26, 27, 53].map(letterOf), ["A", "Z", "AA", "BA"]);
});

test("the value follows the name, and notes go where KiCad has them", () => {
  let d = renamed(draft(), "LM358");
  assert.deepEqual([d.name, d.fields[1]!.said], ["LM358", "LM358"]);
  d = renamed(withField(d, "Value", "dual"), "LM324");
  assert.equal(d.fields[1]!.said, "dual");
  d = withField(withField(withField(d, "MPN", "1"), "ki_fp_filters", "SO*"), "ki_keywords", "");
  assert.deepEqual(d.fields.map((f) => f.name), ["Reference", "Value", "MPN", "ki_fp_filters"]);
});

test("a table gives the pins that are there their names and types", () => {
  const rows = [{ number: "1", name: "VDD", does: "power_in", shape: "line", side: "", unit: 1, others: [] }, { number: "9", name: "X", does: "input", shape: "line", side: "", unit: 1, others: [] }];
  const { draft: now, done, left } = filled(draft(body, pin("1", -7.62, 0), pin("2", 0, 0)), rows);
  assert.deepEqual([done, left, now.items.map((i) => i.name)], [1, ["9"], ["", "VDD", "N2"]]);
  assert.deepEqual(rowsOf(now).map((r) => [r.number, r.side]), [["1", "left"], ["2", "left"]]);
  assert.deepEqual(moved(body, [0.1, 0.2]).points[0], [-4.98, -4.88]);
});

test("a supply for one sheet has the net of the other, and a name and a description of its own", () => {
  const gnd: Draft = { ...draft(pin("1", 0, 0)), name: "GND", power: "global", fields: [made("property", [[0, 0]], { name: "Value", said: "GND" }), made("property", [[0, 0]], { name: "Description", said: 'Power symbol creates a global label with name "GND" , ground' })] };
  const local = forOneSheet(gnd);
  assert.deepEqual([local.name, local.power, ...local.fields.map((f) => f.said)], ["GND_Sheet", "local", "GND", 'Power symbol creates a local label with name "GND" , ground']);
  assert.deepEqual([local.items, gnd.name, gnd.power], [gnd.items, "GND", "global"], "it is drawn the same, and the other one stays as it was");
});
