// Wires that are drawn: where they turn, and what is connected then.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { isLine, type Line, type Spot, Wiring, wiringOf } from "./follow.ts";
import { openProject } from "./project.ts";
import type { Piece, Point } from "./types.ts";
import { arrives, BENDS, clash, crossAt, crossesFor, drawn, freeSide, groupsByName, unused, wayTo } from "./wires.ts";

const { sheets } = await openProject(fileURLToPath(new URL("../examples/night-light/night-light.kicad_pro", import.meta.url)), (p) => readFile(p));

const piece = (id: string, kind: string, more: Partial<Piece> = {}): Piece => ({ id, kind, locked: false, items: [], ...more });
/** A sheet, as `wire 0,0 10,0`, `pin 5,0`, `label 5,0 VIN`, `entry 5,0`, `dot 5,0`, `cross 5,0`. */
function sheet(...all: string[]): Wiring {
  const wiring = new Wiring();
  for (const [n, said] of all.entries()) {
    const [kind, ...rest] = said.split(" "), [a, b] = rest.map((p) => p.split(",").map(Number) as unknown as Point);
    if (kind === "wire" || kind === "bus") wiring.add({ from: piece(said, kind), bus: kind === "bus", ends: [a!, b!] });
    else if (kind === "entry") {
      const from = piece(said, "bus_entry");
      for (const by of [0, 2]) wiring.add({ from, at: [a![0] + by, a![1] + by], kind: "pin" });
    }
    else if (kind === "label") wiring.add({ from: piece(said, "label", { items: [{ str: rest[1] } as never] }), at: a!, kind: "label" });
    else if (kind === "supply") wiring.add({ from: piece(said, "symbol", { items: [{ net: rest[1] } as never] }), at: a!, kind: "pin" });
    else wiring.add({ from: piece(`${said} ${n}`, { pin: "symbol", dot: "junction", cross: "no_connect" }[kind!]!), at: a!, kind: ({ pin: "pin", dot: "junction", cross: "cross" } as const)[kind as "pin"] } satisfies Spot);
  }
  return wiring;
}
const said = (lines: Line[]) => lines.map(({ ends }) => ends.map((p) => p.join()).join(" "));
const draw = (on: Wiring, ...way: Point[]) => {
  const d = drawn(on, way);
  return { lines: said(d.lines), dots: d.dots.map((p) => p.join()), removed: d.removed.map((p) => p.id), after: d.after };
};
const isJoined = (w: Wiring, a: Point, b: Point) => w.joined(a, b);

test("a wire turns at right angles, by half of one, or goes straight", () => {
  assert.deepEqual([wayTo([0, 0], [10, 4], "square"), wayTo([0, 0], [10, 4], "square", true)], [[[10, 0], [10, 4]], [[0, 4], [10, 4]]]);
  assert.deepEqual([wayTo([0, 0], [10, 4], "slanted"), wayTo([0, 0], [10, 4], "slanted", true)], [[[6, 0], [10, 4]], [[4, 4], [10, 4]]]);
  assert.deepEqual([wayTo([0, 0], [-4, 10], "slanted"), wayTo([0, 0], [-4, 10], "free")], [[[0, 6], [-4, 10]], [[-4, 10]]]);
  for (const bend of BENDS) assert.deepEqual([wayTo([1, 2], [1, 9], bend), wayTo([1, 2], [1, 2], bend)], [[[1, 9]], []], `${bend}: straight on, and nowhere`);
  assert.deepEqual(wayTo([0, 0], [5, -5], "slanted"), [[5, -5]]);
});

test("a wire that only crosses another one isn't connected, and has no dot", () => {
  const d = draw(sheet("wire 0,0 10,0"), [5, -5], [5, 5]);
  assert.deepEqual([d.lines, d.dots, isJoined(d.after, [5, -5], [0, 0])], [["5,-5 5,5"], [], false]);
});

test("an entry connects what is at its ends, but not with a bus", () => {
  const all = ["entry 0,0", "wire -9,0 0,0", "wire 2,2 9,2"];
  assert.ok(isJoined(sheet(...all), [-9, 0], [9, 2]));
  for (const bus of ["bus 0,-9 0,9", "bus 2,2 2,9"]) assert.ok(!isJoined(sheet(...all, bus), [-9, 0], [9, 2]), bus);
});

test("where three ends meet there is a dot, and where two meet there is none", () => {
  assert.deepEqual(draw(sheet("wire 0,0 10,0"), [10, 0], [10, 5]).dots, []);
  const tee = draw(sheet("wire 0,0 10,0"), [5, 0], [5, 5]);
  assert.deepEqual([tee.dots, isJoined(tee.after, [5, 5], [0, 0])], [["5,0"], true]);
  assert.deepEqual(draw(sheet("wire 0,0 10,0", "wire 10,0 20,0"), [10, 0], [10, 5]).dots, ["10,0"]);
  assert.deepEqual(draw(sheet("wire 0,0 10,0", "pin 10,0"), [10, 0], [10, 5]).dots, ["10,0"], "a pin counts as well");
  assert.deepEqual(draw(sheet("wire 0,0 10,0", "wire 10,0 20,0", "dot 10,0"), [10, 0], [10, 5]).dots, [], "there is one already");
});

test("a wire over a pin or the end of another one is connected to it, and shows that with a dot", () => {
  const d = draw(sheet("pin 5,0", "wire 7,0 7,9"), [0, 0], [10, 0]);
  assert.deepEqual([d.lines, d.dots], [["0,0 10,0"], ["5,0", "7,0"]]);
});

test("a wire along another one isn't drawn twice", () => {
  assert.deepEqual(draw(sheet("wire 0,0 10,0"), [2, 0], [8, 0]).lines, []);
  assert.deepEqual(draw(sheet("wire 0,0 10,0"), [5, 0], [15, 0]).lines, ["10,0 15,0"]);
  assert.deepEqual(draw(sheet("wire 2,0 4,0", "wire 8,0 6,0"), [10, 0], [0, 0]).lines, ["10,0 8,0", "6,0 4,0", "2,0 0,0"]);
  // Over itself, and back again.
  const back = draw(sheet(), [0, 0], [10, 0], [4, 0], [4, 5]);
  assert.deepEqual([back.lines, back.dots], [["0,0 10,0", "4,0 4,5"], ["4,0"]]);
  assert.deepEqual(draw(sheet("bus 0,0 10,0"), [2, 0], [8, 0]).lines, ["2,0 8,0"], "a bus is something else");
});

test("corners that are none are left out", () => {
  assert.deepEqual(draw(sheet(), [0, 0], [5, 0], [5, 0], [10, 0], [10, 5]).lines, ["0,0 10,0", "10,0 10,5"]);
  assert.deepEqual(draw(sheet(), [3, 3], [3, 3]).lines, []);
});

test("a pin that gets a wire loses its no-connect mark, and others keep theirs", () => {
  const d = draw(sheet("pin 0,0", "cross 0,0", "pin 0,5", "cross 0,5"), [0, 0], [10, 0]);
  assert.deepEqual(d.removed, ["cross 0,0 1"]);
});

test("a wire has arrived at what it can be connected to", () => {
  const on = sheet("wire 0,0 10,0", "pin 20,0", "label 30,0 VIN", "bus 0,9 10,9", "cross 40,0");
  const at = (x: number, y: number, bus = false) => arrives(on, [x, y], bus);
  assert.deepEqual([at(0, 0), at(5, 0), at(20, 0), at(30, 0), at(5, 1), at(5, 9), at(40, 0)], [true, true, true, true, false, false, false]);
  assert.deepEqual([at(5, 9, true), at(5, 0, true)], [true, false]);
});

test("it is noticed when two nets with names of their own become one", () => {
  const is = (on: Wiring, ...way: Point[]) => clash(on, drawn(on, way).after), two = sheet("wire 0,0 10,0", "label 0,0 VIN", "wire 0,5 10,5", "label 0,5 DIM", "supply 20,0 GND", "wire 0,9 5,9");
  assert.deepEqual([is(two, [10, 0], [10, 5]), is(two, [10, 0], [20, 0]), is(two, [5, 9], [10, 5])], [["DIM", "VIN"], ["GND", "VIN"], []]);
  assert.deepEqual(is(sheet("label 0,0 VIN", "label 9,0 VIN"), [0, 0], [9, 0]), [], "they are the same");
  // That was so before.
  const both = sheet("wire 0,0 10,0", "label 0,0 VIN", "label 10,0 DIM");
  assert.deepEqual(is(both, [5, 0], [5, 5]), []);
});

test("the nets of the example are known by their labels and supplies", () => {
  const [root, channel] = sheets.map(wiringOf) as [Wiring, Wiring];
  const place = (on: Wiring, kind: string, name: string) => [...on.things].find((t): t is Spot => !isLine(t) && t.from?.kind === kind && !t.from.ref && t.from.items.some((i) => i.str === name))!.at;
  const joins = (on: Wiring, a: Point, b: Point) => clash(on, drawn(on, [a, b]).after);
  const vin = place(root, "label", "VIN"), dim = place(root, "label", "DIM"), gnd = place(root, "symbol", "GND");
  assert.deepEqual([joins(root, vin, dim), joins(root, vin, gnd)], [["DIM", "VIN"], ["GND", "VIN"]]);
  assert.deepEqual(joins(channel, place(channel, "hierarchical_label", "GATE"), place(channel, "label", "DRAIN")), ["DRAIN", "GATE"]);
});

test("the unused pins of a part are those without anything", () => {
  const on = new Wiring(), part = piece("U1", "symbol"), pin = (x: number) => on.add<Spot>({ from: part, at: [x, 0], kind: "pin" });
  [0, 1, 2, 3, 4].forEach(pin);
  on.add({ from: null, bus: false, ends: [[1, 0], [1, 5]] }), on.add({ from: null, at: [2, 0], kind: "label" }), on.add({ from: null, at: [3, 0], kind: "cross" }), on.add({ from: piece("R1", "symbol"), at: [4, 0], kind: "pin" });
  assert.deepEqual(unused(on, part), [[0, 0]]);
  assert.equal(crossesFor(on, [part, part]).length, 1);
  assert.deepEqual(crossesFor(on, []), []);
});

test("a no-connect mark goes on a pin that is free, and a second click takes it away", () => {
  const on = sheet("pin 0,0", "pin 5,0", "wire 5,0 9,0", "pin 10,0", "cross 10,0", "wire 0,9 9,9"), put = crossAt(on, [0, 0]);
  assert.match(JSON.stringify(put), /^\[\{"add":\{"pieces":\["\(no_connect \(at 0 0\) \(uuid /);
  assert.deepEqual(crossAt(on, [10, 0]), [{ remove: { ids: ["cross 10,0 4"] } }]);
  assert.deepEqual([crossAt(on, [5, 0]), crossAt(on, [0, 9]), crossAt(on, [3, 3])], ["That pin is connected.", "A no-connect mark goes on a pin.", "A no-connect mark goes on a pin."]);
});

test("the pins of the example are connected as its netlist has them", () => {
  // That of KiCad, without what is only connected by way of another sheet.
  assert.deepEqual(groupsByName(sheets[0]!), [["C1.1", "J1.1", "U1.5"], ["C1.2", "J1.3", "U1.6"], ["J1.2", "U1.1", "U1.3"], ["U1.2"], ["U1.4"]]);
});

test("whatever is drawn on a sheet, what is connected is what the drawing shows", () => {
  let seed = 20270101;
  const roll = (n: number) => ((seed = (Math.imul(seed, 1103515245) + 12345) & 0x7fffffff) >> 8) % n;
  for (const doc of sheets.slice(0, 2)) {
    const places = [...wiringOf(doc).things].flatMap((t) => (isLine(t) ? t.ends : [t.at]));
    for (let n = 0; n < 60; n++) {
      let on = wiringOf(doc);
      for (let m = 0; m < 4; m++) {
        const from = places[roll(places.length)]!, to: Point = roll(2) ? places[roll(places.length)]! : [from[0] + (roll(31) - 15) * 1.27, from[1] + (roll(31) - 15) * 1.27];
        on = drawn(on, [from, ...wayTo(from, to, BENDS[roll(3)]!, !roll(2))]).after;
      }
      const all = [...on.things].filter(isLine);
      for (const l of all) {
        for (const other of on.touching(l)) {
          if (!isLine(other)) continue;
          // They meet with their ends, or there is a dot. They are never on top of each other.
          const shared = [...l.ends, ...other.ends].filter((p) => [l, other].every((t) => on.at(p).ends.includes(t) || on.at(p).through.includes(t)));
          for (const p of shared) assert.ok(on.at(p).ends.includes(l) && on.at(p).ends.includes(other) || on.at(p).spots.some((s) => s.kind === "junction"), `${doc.name}: no dot at ${p}`);
          assert.ok(new Set(shared.map((p) => p.map((v) => v.toFixed(4)).join())).size < 2, `${doc.name}: two wires on top of each other at ${shared.join(" and ")}`);
        }
      }
    }
  }
});

test("a label turns to the side where nothing is yet", () => {
  const free = (...all: string[]) => freeSide(sheet(...all), [0, 0]);
  assert.deepEqual([free("wire -9,0 0,0"), free("wire 0,0 9,0"), free("wire 0,0 0,9"), free("wire 0,0 0,-9")], [0, 180, 90, 270]);
  assert.equal(free("wire -9,0 9,0"), 90, "on the middle of a wire it stands on it");
  assert.equal(free("wire 0,-9 0,9"), 0);
  assert.equal(free("wire -9,0 0,0", "wire 0,0 9,0", "wire 0,-9 0,0"), 270);
  assert.deepEqual([free("wire 5,5 9,9"), free("wire -9,0 9,0", "wire 0,-9 0,9")], [null, null]);
  // What belongs on a bus stands across it, also at its end.
  const across = (...all: string[]) => freeSide(sheet(...all), [0, 0], true);
  assert.deepEqual([across("bus 0,0 0,9"), across("bus 0,-9 0,0"), across("bus 0,-9 0,9"), across("bus -9,0 0,0")], [0, 0, 0, 90]);
  assert.deepEqual([across("bus 0,0 0,9", "wire 0,0 9,0"), across("bus 5,5 5,9")], [180, null]);
  // A pin points away from its part.
  const wiring = wiringOf(sheets[0]!), pins = [...wiring.things].filter((t): t is Spot => !isLine(t) && t.kind === "pin" && !wiring.at(t.at).ends.length);
  assert.ok(pins.every((p) => freeSide(wiring, p.at) !== null));
});
