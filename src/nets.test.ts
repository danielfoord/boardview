// What is one net on a sheet, by wires and by names. Each of these was asked of KiCad 10.
import assert from "node:assert/strict";
import { test } from "node:test";
import { openProject } from "./project.ts";

type At = readonly [x: number, y: number];
const LIBRARY = `(lib_symbols
  (symbol "t:Pin" (symbol "Pin_1_1" (pin passive line (at 0 0 0) (length 2) (name "") (number "1"))))
  (symbol "t:Supply" (power global) (symbol "Supply_1_1" (pin power_in line (at 0 0 0) (length 0) (name "") (number "1"))))
  (symbol "t:Flag" (power global) (symbol "Flag_1_1" (pin power_out line (at 0 0 0) (length 0) (name "") (number "1"))))
  (symbol "t:Own" (power local) (symbol "Own_1_1" (pin power_in line (at 0 0 0) (length 0) (name "") (number "1")))))`;
let count = 0;
const id = () => `(uuid "${++count}")`;
const symbol = (name: string, ref: string, value: string, [x, y]: At) =>
  `(symbol (lib_id "t:${name}") (at ${x} ${y} 0) (unit 1) ${id()} (property "Reference" "${ref}" (at ${x} ${y} 0)) (property "Value" "${value}" (at ${x} ${y} 0)))`;
const pin = (ref: string, at: At) => symbol("Pin", ref, "Pin", at);
const supply = (name: string, at: At) => symbol("Supply", "#PWR1", name, at);
const own = (name: string, at: At) => symbol("Own", "#PWR1", name, at);
const line = (kind: string, [a, b]: At, [c, d]: At) => `(${kind} (pts (xy ${a} ${b}) (xy ${c} ${d})) ${id()})`;
const wire = (a: At, b: At) => line("wire", a, b), bus = (a: At, b: At) => line("bus", a, b);
const dot = ([x, y]: At) => `(junction (at ${x} ${y}) (diameter 0) ${id()})`;
const entry = ([x, y]: At) => `(bus_entry (at ${x} ${y}) (size 2.54 2.54) ${id()})`;
const named = (kind: string) => (text: string, [x, y]: At) => `(${kind} "${text}" (shape input) (at ${x} ${y} 0) (effects (font (size 1.27 1.27)) (justify left)) ${id()})`;
const label = named("label"), global = named("global_label"), above = named("hierarchical_label");

async function docOf(...all: string[]) {
  const text = `(kicad_sch (version 20260306) (generator "eeschema") (uuid "root") (paper "A4") ${LIBRARY} ${all.join("\n")})`;
  const project = await openProject("/up/lamp.kicad_pro", async (path) => {
    if (!/_(pro|sch)$/.test(path)) throw new Error(`There is no ${path}`);
    return new TextEncoder().encode(path.endsWith("pro") ? "{}" : text);
  });
  return project.sheets[0]!;
}
/** The pins of each net, as "VIN: P1 P2". Those that nothing is connected to are left out. */
async function nets(...all: string[]): Promise<string> {
  const doc = await docOf(...all), on = new Map<string, string[]>();
  for (const { ref, pads } of doc.parts) for (const { net } of pads) if (net) on.set(net, [...(on.get(net) ?? []), ref]);
  return [...on].map(([net, refs]) => `${net.replace(/^Wire.*/, "–")}: ${refs.sort().join(" ")}`).sort().join(", ");
}

test("a wire is joined at its ends, and in its middle only by a dot or a label", async () => {
  const one = [wire([0, 0], [20, 0]), pin("P1", [0, 0])];
  assert.equal(await nets(...one, pin("P2", [20, 0])), "–: P1 P2");
  assert.equal(await nets(...one, label("MID", [10, 0])), "MID: P1");
  assert.doesNotMatch(await nets(...one, pin("P2", [10, 0])), /P1 P2/);
  assert.equal(await nets(...one, pin("P2", [10, 0]), dot([10, 0])), "–: P1 P2");
  const tee = [...one, wire([10, 0], [10, 9]), pin("P2", [10, 9])];
  assert.equal(await nets(...tee), "–: P1, –: P2");
  assert.equal(await nets(...tee, dot([10, 0])), "–: P1 P2");
});

test("what has one name on a sheet is one net, also under a stronger name", async () => {
  assert.equal(await nets(pin("P1", [0, 0]), label("X", [0, 0]), pin("P2", [0, 9]), supply("X", [0, 9]), pin("P3", [0, 18]), above("X", [0, 18])), "X: P1 P2 P3");
  assert.equal(await nets(pin("P1", [0, 0]), label("A", [0, 0]), label("B", [0, 0]), pin("P2", [0, 9]), label("B", [0, 9])), "A: P1 P2");
  assert.equal(await nets(pin("P1", [0, 0]), label("B", [0, 0]), supply("VCC", [0, 0]), pin("P2", [0, 9]), label("B", [0, 9])), "VCC: P1 P2");
});

test("the strongest name counts, and of two the first one", async () => {
  const on = (...all: string[]) => nets(pin("P1", [0, 0]), ...all);
  assert.equal(await on(supply("A", [0, 0]), global("Z", [0, 0])), "Z: P1");
  assert.equal(await on(own("A", [0, 0]), supply("Z", [0, 0])), "Z: P1");
  assert.equal(await on(label("A", [0, 0]), own("Z", [0, 0])), "Z: P1");
  assert.equal(await on(above("A", [0, 0]), label("Z", [0, 0])), "Z: P1");
  assert.equal(await on(label("B2", [0, 0]), label("B10", [0, 0])), "B10: P1");
  assert.equal(await on(label("zz", [0, 0]), label("ZA", [0, 0])), "ZA: P1");
  for (const value of ["PWR_FLAG", "FED"]) assert.equal(await on(pin("P2", [0, 0]), symbol("Flag", "#FLG1", value, [0, 0])), "–: P1 P2", "a flag for the rule check is no name");
});

test("a bus and a wire on top of each other have nothing to do with each other", async () => {
  const all = [bus([0, 0], [0, 20]), label("D[0..3]", [0, 10]), entry([0, 4]), wire([2.54, 6.54], [20, 6.54]), pin("P1", [20, 6.54])];
  assert.equal(await nets(...all, label("D1", [10, 6.54])), "D1: P1");
  const doc = await docOf(...all);
  assert.equal([...doc.pieces.values()].find((p) => p.kind === "bus")!.items[0]!.net, "D[0..3]", "a label in the middle of a bus names it");
});
