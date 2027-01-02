// Drawing wires with clicks, on a sheet of the example. The app is a stand-in that adds what it is asked to.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import type { Act } from "./acts.ts";
import { Drawer, type WireDesk } from "./drawer.ts";
import { isLine, type Spot, wiringOf } from "./follow.ts";
import type { Drawing } from "./mover.ts";
import type { Pointer } from "./pane.ts";
import { openProject } from "./project.ts";
import { thing } from "./select.ts";
import type { Doc, Piece, Point, Selection } from "./types.ts";

const project = await openProject(fileURLToPath(new URL("../examples/night-light/night-light.kicad_pro", import.meta.url)), (p) => readFile(p));
const root = project.sheets[0]!;
const at = (x: number, y: number, more: Partial<Pointer> = {}): Pointer => ({ at: [x, y], tolerance: 0.5, reach: 0.5, shift: false, free: false, ...more });
const plain = (p: Point) => p.map((v) => Number(v.toFixed(4))) as Point;
const pinsOf = (ref: string) => [...wiringOf(root).things].filter((t): t is Spot => !isLine(t) && t.kind === "pin" && t.from?.ref === ref);
const label = (name: string) => plain([...wiringOf(root).things].find((t): t is Spot => !isLine(t) && t.kind === "label" && t.from!.items[0]!.str === name)!.at);

class View implements Drawing {
  doc: Doc | null = root;
  view = { x: 0, y: 0, flipped: false };
  over = null;
  take() {}
  draw() {}
}
class Window implements WireDesk<string, View> {
  tab = "one";
  pane = new View();
  edits = true;
  old = false;
  did: { name: string; acts: Act[] }[] = [];
  notices: string[] = [];
  selection: Selection = [];
  selected = () => ({ pane: this.pane, selection: this.selection });
  front = () => this.tab;
  canEdit = () => this.edits;
  isOld = () => this.old;
  grid = () => ({ size: 1.27, origin: [0, 0] as Point });
  hidden = () => new Set<string>();
  notice = (text: string) => void this.notices.push(text);
  point = () => {};
  async act(_: string, name: string, file: string, acts: Act[]) {
    assert.equal(file, root.file);
    this.did.push({ name, acts });
    const doc = this.pane.doc!, pieces = new Map(doc.pieces);
    for (const a of acts) {
      if ("remove" in a) a.remove.ids.forEach((id) => pieces.delete(id));
      if ("add" in a) for (const text of a.add.pieces) pieces.set(text, pieceOf(text));
    }
    this.pane.doc = { ...doc, pieces };
  }
}
function pieceOf(text: string): Piece {
  const points = [...text.matchAll(/\((?:xy|at) (\S+) ([^\s)]+)\)/g)].map((m): Point => [Number(m[1]), Number(m[2])]), kind = /^\((\w+)/.exec(text)![1]!;
  return { id: text, kind, locked: false, at: /^(wire|bus)$/.test(kind) ? undefined : points[0], items: /^(wire|bus)$/.test(kind) ? [{ layer: kind === "bus" ? "Buses" : "Wires", x: 0, y: 0, points }] : [] };
}
function drawing() {
  const window = new Window(), drawer = new Drawer(window), { pane } = window;
  return { window, drawer, pane, click: (x: number, y: number, double = false) => drawer.click(pane, at(x, y), double), move: (x: number, y: number) => drawer.hover(pane, at(x, y)) };
}
/** The wires that were asked for, and the dots. */
const made = (w: Window) => w.did.map(({ acts }) => acts.flatMap((a) => ("add" in a ? a.add.pieces : [])).map((t) => `${/^\((\w+)/.exec(t)![1]} ${[...t.matchAll(/\((?:xy|at) ([^)]+)\)/g)].map((m) => m[1]).join(", ")}`));
// Nothing is there.
const FREE: Point = [25.4, 101.6];

test("a click begins a wire, the next ones give it corners, and a click in the same place ends it", async () => {
  const { window, drawer, click } = drawing(), [x, y] = FREE;
  await click(x, y), await click(x + 12.7, y + 5.08);
  assert.deepEqual([window.did, drawer.isDrawing()], [[], true]);
  await click(x + 12.7, y + 10.16), await click(x + 12.7, y + 10.16);
  assert.deepEqual([made(window), drawer.isDrawing(), window.did[0]!.name], [[["wire 25.4 101.6, 38.1 101.6", "wire 38.1 101.6, 38.1 111.76"]], false, "Draw a Wire"]);
});

test("a bus is drawn like a wire, and only ends at a bus or a pin", async () => {
  const { window, drawer, pane, click, move } = drawing(), [x, y] = FREE;
  drawer.bus = true;
  await click(x, y), await click(x + 12.7, y), await click(x + 12.7, y);
  assert.deepEqual([made(window), window.did[0]!.name], [[["bus 25.4 101.6, 38.1 101.6"]], "Draw a Bus"]);
  // From below to the middle of the first one.
  await click(x + 5.08, y + 12.7);
  move(x + 5.08, y);
  assert.deepEqual([drawer.sketch(pane)!.ends, drawer.sketch(pane)!.dots.map(plain)], [true, [[30.48, 101.6]]]);
  await click(x + 5.08, y);
  assert.deepEqual([made(window)[1], drawer.isDrawing()], [["bus 30.48 114.3, 30.48 101.6", "junction 30.48 101.6"], false]);
  // A wire can't be connected to one like that, and the other way around.
  drawer.bus = false;
  await click(x + 2.54, y - 12.7), move(x + 2.54, y);
  assert.deepEqual([drawer.sketch(pane)!.ends, drawer.sketch(pane)!.dots], [false, []]);
  drawer.drop();
  drawer.bus = true;
  const vin = label("VIN");
  await click(vin[0], vin[1] - 15.24);
  const pin = plain(pinsOf("J1")[0]!.at);
  move(...pin);
  assert.equal(drawer.sketch(pane)!.ends, true);
});

test("one click on something to connect to ends it", async () => {
  const { window, drawer, click } = drawing(), [x, y] = label("VIN");
  await click(x, y - 15.24), await click(x, y);
  assert.deepEqual([window.did.length, drawer.isDrawing()], [1, false]);
  assert.ok(wiringOf(window.pane.doc!).joined([x, y], [x, y - 15.24]));
});

test("from pin to pin it takes two clicks, and both are connected then", async () => {
  const { window, drawer, click } = drawing(), a = plain(pinsOf("C1")[0]!.at), b = plain(pinsOf("J1")[0]!.at);
  await click(...a), await click(...b);
  assert.deepEqual([window.did.length <= 1, drawer.isDrawing()], [true, false]);
  assert.ok(wiringOf(window.pane.doc!).joined(a, b));
});

test("a wire leaves a pin the way the pin points, and arrives at one the same way", () => {
  const { drawer, pane, click, move } = drawing(), pin = pinsOf("U1").find((t) => Math.abs(t.out![0]) > Math.abs(t.out![1]))!, [x, y] = plain(pin.at), way = Math.sign(pin.out![0]);
  void click(x, y);
  // It is farther down than to the side, and still goes to the side first.
  move(x + way * 5.08, y + 101.6);
  assert.deepEqual(drawer.sketch(pane)!.way.map(plain), [[x, y], [x + way * 5.08, y], [x + way * 5.08, y + 101.6]].map((p) => plain(p as Point)));
  drawer.drop();
  void click(x + way * 5.08, y + 101.6);
  move(x, y);
  assert.deepEqual(drawer.sketch(pane)!.way.map(plain).at(-2), plain([x + way * 5.08, y]));
});

test("the corner can be on the other side, and the wire can turn in other ways", () => {
  const { drawer, pane, click, move } = drawing(), [x, y] = FREE, way = () => drawer.sketch(pane)!.way.map(plain).slice(1);
  void click(x, y);
  move(x + 12.7, y + 5.08);
  assert.deepEqual(way(), [[38.1, 101.6], [38.1, 106.68]]);
  drawer.switchSide();
  assert.deepEqual(way(), [[25.4, 106.68], [38.1, 106.68]]);
  assert.equal(drawer.switchBend(), "slanted");
  assert.deepEqual(way(), [[30.48, 106.68], [38.1, 106.68]]);
  assert.equal(drawer.switchBend(), "free");
  assert.deepEqual(way(), [[38.1, 106.68]]);
  // The side is only for this corner, and the way to turn stays.
  void click(x + 12.7, y + 5.08);
  assert.deepEqual([drawer.switchBend(), drawer.bend], ["square", "square"]);
});

test("the last corner can be taken back, and in the end the beginning", async () => {
  const { window, drawer, pane, click, move } = drawing(), [x, y] = FREE;
  await click(x, y), await click(x + 12.7, y), await click(x + 12.7, y + 12.7);
  assert.equal(drawer.back(), true);
  move(x + 25.4, y);
  assert.deepEqual(drawer.sketch(pane)!.way.map(plain), [[25.4, 101.6], [38.1, 101.6], [50.8, 101.6]]);
  assert.deepEqual([drawer.back(), drawer.back(), drawer.isDrawing(), drawer.back()], [true, true, false, false]);
  await click(x, y);
  assert.deepEqual([drawer.drop(), drawer.drop(), window.did], [true, false, []]);
});

test("a wire can be dragged from one place to another", async () => {
  const { window, drawer, pane, click } = drawing(), [x, y] = label("VIN"), from = at(x, y - 15.24);
  const drag = drawer.dragging(pane, from)!;
  drag.move(at(x, y - 5.08));
  assert.deepEqual(drawer.sketch(pane)!.way.map(plain), [[x, y - 15.24], [x, y - 5.08]].map((p) => plain(p as Point)));
  drag.end(at(x, y));
  assert.deepEqual([window.did.length, drawer.isDrawing()], [1, false]);
  // Let go over nothing, it goes on with clicks. One that is begun isn't begun again.
  drawer.dragging(pane, at(...FREE))!.end(at(FREE[0] + 12.7, FREE[1]));
  assert.deepEqual([window.did.length, drawer.isDrawing(), drawer.dragging(pane, from)], [1, true, null]);
  await click(FREE[0] + 12.7, FREE[1]);
  assert.deepEqual([made(window)[1], drawer.isDrawing()], [["wire 25.4 101.6, 38.1 101.6"], false]);
  drawer.dragging(pane, at(...FREE))!.cancel();
  assert.equal(drawer.isDrawing(), false);
});

test("Enter ends it where the pointer is", () => {
  const { window, drawer, click, move } = drawing(), [x, y] = FREE;
  assert.equal(drawer.endHere(), false);
  void click(x, y), move(x + 12.7, y);
  assert.deepEqual([drawer.endHere(), made(window), drawer.isDrawing()], [true, [["wire 25.4 101.6, 38.1 101.6"]], false]);
  // Where it began there is nothing to draw.
  void click(x, y + 5.08);
  assert.deepEqual([drawer.endHere(), window.did.length, drawer.isDrawing()], [true, 1, false]);
});

test("pins that stay open get their marks one by one, or all of a part at once", async () => {
  const { window, drawer, pane } = drawing(), open = pinsOf("U1").filter((t) => [...wiringOf(root).touching(t)].length === 0), pin = pinsOf("C1")[0]!;
  await drawer.mark(pane, at(...FREE)), await drawer.mark(pane, at(...plain(pin.at))), await drawer.markUnused();
  assert.deepEqual([window.did, window.notices], [[], ["A no-connect mark goes on a pin.", "That pin is connected.", "Select the parts with the pins that stay open."]]);
  // U1 has nothing open in the example, so that a wire has to go first.
  assert.equal(open.length, 0);
  const on = pinsOf("U1")[0]!, held = [...wiringOf(root).at(on.at).ends, ...wiringOf(root).at(on.at).through].map((l) => l.from!.id), labels = wiringOf(root).at(on.at).spots.flatMap((s) => (s.kind === "label" ? [s.from!.id] : []));
  const without = () => (pane.doc = { ...root, pieces: new Map([...root.pieces].filter(([id]) => !held.includes(id) && !labels.includes(id))) });
  without(), window.selection = [thing(on.from!)];
  await drawer.markUnused();
  assert.deepEqual([window.did.at(-1)!.name, made(window).at(-1)!.includes(`no_connect ${plain(on.at).join(" ")}`)], ["Mark Unused Pins as Not Connected", true]);
  await drawer.markUnused();
  assert.match(window.notices.at(-1)!, /^Nothing is left to mark/);
  // And a click takes it away again, and puts it back.
  await drawer.mark(pane, at(...plain(on.at)));
  assert.deepEqual([window.did.at(-1)!.name, Object.keys(window.did.at(-1)!.acts[0]!)], ["Remove a No-Connect Mark", ["remove"]]);
  await drawer.mark(pane, at(...plain(on.at)));
  assert.deepEqual([window.did.at(-1)!.name, made(window).at(-1)], ["Mark a Pin as Not Connected", [`no_connect ${plain(on.at).join(" ")}`]]);
});

test("a double click ends it, and doesn't begin another one", async () => {
  const { window, drawer, click } = drawing(), [x, y] = FREE;
  await click(x, y), await click(x + 12.7, y), await click(x + 12.7, y, true);
  assert.deepEqual([made(window), drawer.isDrawing()], [[["wire 25.4 101.6, 38.1 101.6"]], false]);
  // The first of two that end at a pin has ended it already.
  const [u, v] = label("VIN");
  await click(u, v - 15.24), await click(u, v), await click(u, v, true);
  assert.deepEqual([window.did.length, drawer.isDrawing()], [2, false]);
});

test("before the click it shows where there will be a dot, and which nets would become one", () => {
  const { drawer, pane, click, move } = drawing(), vin = label("VIN"), dim = label("DIM");
  move(...vin);
  assert.deepEqual([drawer.sketch(pane)!.way, drawer.sketch(pane)!.ends], [[], true], "nothing is begun yet");
  // From above it only crosses a wire. From below it goes over the pins of U1 and its GND.
  void click(vin[0], vin[1] - 15.24), move(...vin);
  assert.deepEqual([drawer.sketch(pane)!.clash, drawer.sketch(pane)!.ends, drawer.sketch(pane)!.dots], [[], true, []]);
  drawer.drop();
  void click(vin[0], vin[1] + 50.8), move(...vin);
  assert.deepEqual([drawer.sketch(pane)!.clash, drawer.sketch(pane)!.dots.length > 0], [["GND", "VIN"], true]);
  drawer.drop();
  void click(...vin), drawer.switchBend(), drawer.switchBend();
  move(...dim);
  assert.deepEqual(drawer.sketch(pane)!.clash, ["DIM", "VIN"]);
  move(dim[0] + 101.6, dim[1] + 101.6);
  assert.deepEqual([drawer.sketch(pane)!.clash, drawer.sketch(pane)!.ends], [[], false]);
});

test("one that was begun goes on after an edit, and not on another sheet or in another tab", async () => {
  const { window, drawer, pane, click } = drawing(), [x, y] = FREE;
  await click(x, y);
  pane.doc = { ...pane.doc! };
  assert.equal(drawer.isDrawing(), true);
  pane.doc = project.sheets[1]!;
  assert.equal(drawer.isDrawing(), false);
  pane.doc = root;
  await click(x, y);
  window.tab = "two";
  assert.equal(drawer.isDrawing(), false);
});

test("nothing is drawn on a board, on the version on the disk, or where nothing may be edited", async () => {
  const { window, drawer, pane, click } = drawing(), [x, y] = FREE;
  pane.doc = project.board!;
  await click(x, y);
  pane.doc = root, window.old = true;
  await click(x, y);
  window.old = false, window.edits = false;
  await click(x, y);
  assert.deepEqual([drawer.isDrawing(), window.did, window.notices.length], [false, [], 1]);
});
