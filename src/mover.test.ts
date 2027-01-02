// What clicks, keys and the pointer do with what is moved, pasted and placed, on the sheets and the board of an example.
// The window and the app are stand-ins: the app here does to the drawing what it is asked to.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { beforeEach, mock, test } from "node:test";
import { fileURLToPath } from "node:url";
import type { Act } from "./acts.ts";
import { cornerAt, isLine, wiringOf } from "./follow.ts";
import { type Copy, type Desk, type Drawing, Mover, type Next, NUDGED } from "./mover.ts";
import type { Pointer } from "./pane.ts";
import { openProject } from "./project.ts";
import { thing } from "./select.ts";
import { type Step, through } from "./steps.ts";
import type { Doc, Piece, Point, Selection } from "./types.ts";
import { freeSide } from "./wires.ts";

// Pictures are put together, but nobody looks at them.
Object.assign(globalThis, { Path2D: class { constructor() { return new Proxy({}, { get: () => () => {} }); } } });
// However busy the computer is: a drawing that takes long follows a moment later.
mock.method(performance, "now", () => 0);

const project = await openProject(fileURLToPath(new URL("../examples/night-light/night-light.kicad_pro", import.meta.url)), (p) => readFile(p));
const sheet = project.sheets[0]!, board = project.board!;
const partOf = (docs: Doc[], ref: string) => docs.flatMap((d) => [...d.pieces.values()]).find((p) => p.ref === ref)!;
const R = partOf(project.sheets, "R1"), C1 = partOf([sheet], "C1");
const plain = (v: number) => Number(v.toFixed(6));
const jointOf = (p: Piece) => p.items.find((i) => i.joint)!.joint!.map(plain) as Point;

const at = (x: number, y: number, more: Partial<Pointer> = {}): Pointer => ({ at: [x, y], tolerance: 0.5, reach: 0.5, shift: false, free: false, ...more });
/** Until everything that waits for nothing has gone on. */
const soon = () => new Promise<void>((done) => setImmediate(done));

/** A piece that was taken somewhere. */
function gone(p: Piece, steps: readonly Step[], id = p.id): Piece {
  const to = through(steps), turned = steps.reduce((sum, s) => sum + ("turn" in s ? s.turn.by : 0), 0);
  return { ...p, id, at: p.at && to(p.at), angle: ((((p.angle ?? 0) + turned) % 360) + 360) % 360, items: p.items.map((i) => ({ ...i, ...(([x, y]) => ({ x, y }))(to([i.x, i.y])), points: i.points?.map(to), joint: i.joint && to(i.joint) })) };
}

class View implements Drawing {
  doc: Doc | null;
  view = { x: 101.6, y: 76.2, flipped: false };
  over: Pointer | null = null;
  without: ReadonlySet<Piece> = new Set();
  constructor(doc: Doc) {
    this.doc = doc;
  }
  take(pieces: ReadonlySet<Piece>) {
    this.without = pieces;
  }
  draw() {}
}

class Window implements Desk<string, View> {
  tab = "one";
  pane: View;
  selection: Selection = [];
  edits = true;
  old = false;
  did: { name: string; acts: Act[] }[] = [];
  notices: string[] = [];
  says = "";
  carrying = false;
  hanging: string | null = null;
  refuses = false;
  texts = new Map<string, Doc>();
  /** The app is at work until this is called. */
  finish: (() => void) | null = null;
  slow = false;
  private count = 0;

  constructor(doc: Doc = sheet) {
    this.pane = new View(doc);
  }
  front = () => this.tab;
  selected = () => ({ pane: this.pane, selection: this.selection });
  select = (what: Selection) => void (this.selection = what);
  canEdit = () => this.edits;
  isOld = () => this.old;
  grid = () => ({ size: 1.27, origin: [0, 0] as Point });
  hidden = () => new Set<string>();
  notice = (text: string) => void this.notices.push(text);
  doing = (name = "") => void (this.says = name);
  carries = (on: boolean) => void (this.carrying = on);
  point = () => {};
  pasting: Desk<string, View>["pasting"] = (pieces, verb, copies) => void (this.hanging = pieces && `${verb} ${copies![0]!.name ?? [...pieces][0]!.ref}`);

  async act(_: string, name: string, file: string, acts: Act[]) {
    if (this.slow) await new Promise<void>((done) => (this.finish = done));
    if (this.refuses) return;
    this.did.push({ name, acts });
    for (const pane of [this.pane]) {
      const doc = pane.doc!, pieces = new Map(doc.pieces);
      assert.equal(file, doc.file);
      for (const a of acts) {
        if ("place" in a) for (const id of a.place.ids) pieces.set(id, gone(pieces.get(id)!, a.place.steps));
        if ("remove" in a) for (const id of a.remove.ids) pieces.delete(id);
        if ("paste" in a) for (const p of this.texts.get(a.paste.text)!.pieces.values()) ((id) => pieces.set(id, gone(p, a.paste.steps, id)))(`new ${++this.count}`);
      }
      pane.doc = { ...doc, pieces };
    }
  }

  /** Something to be pasted, made from a thing of the example. */
  copy(from: Piece, ref: string | undefined = from.ref, more: Partial<Copy> = {}): Copy {
    const own = { ...from, id: `copy of ${ref}`, ref }, text = `${ref} ${this.texts.size}`, doc: Doc = { ...this.pane.doc!, pieces: new Map([[own.id, own]]), parts: [], path: "" };
    this.texts.set(text, doc);
    return { text, doc, steps: [], ...more };
  }
  /** Those that are on the drawing and weren't before. */
  added = () => [...this.pane.doc!.pieces.values()].filter((p) => p.id.startsWith("new "));
  places = () => this.added().map((p) => [p.ref, ...p.at!]);
}

const open: Mover<string, View>[] = [];
beforeEach(() => void (open.length = 0));
/** A part hangs on the pointer, and after it R11, R12 and so on. */
async function placing(window = new Window(), from = R, next?: Next) {
  const mover = new Mover(window);
  let n = 10;
  // What is for a net has no reference.
  await mover.hold(window.pane, [window.copy(from, from.ref && `R${n}`)], null, "Place", next ?? (async () => [window.copy(from, `R${++n}`)]));
  return { window, mover, click: (x: number, y: number) => mover.putDown(window.pane, at(x, y)), move: (x: number, y: number) => mover.carryTo(window.pane, at(x, y)) };
}

test("a click places a part, and the next one hangs on the pointer", async () => {
  const { window, mover, click } = await placing();
  assert.deepEqual([window.hanging, window.says, window.carrying], ["Place R10", "Place R10", true]);
  click(30.48, 165.1), await soon();
  assert.deepEqual([window.places(), window.hanging, mover.holds(window.pane)], [[["R10", 30.48, 165.1]], "Place R11", true]);
  click(45.72, 165.1), await soon();
  click(60.9, 165.2), await soon();
  // On the grid, if nothing is close.
  assert.deepEqual(window.places(), [["R10", 30.48, 165.1], ["R11", 45.72, 165.1], ["R12", 60.96, 165.1]]);
  assert.deepEqual(window.did.map((d) => d.name), ["Place R10", "Place R11", "Place R12"]);
});

test("the second click of a double click places nothing, and a click somewhere else does", async () => {
  const { window, mover, click, move } = await placing();
  click(30.48, 165.1), click(30.48, 165.1), await soon();
  click(30.48, 165.1), await soon();
  assert.equal(window.added().length, 1);
  // It would cover the one that was just placed, so it shows once the pointer moves on.
  assert.equal(mover.picture(window.pane), null);
  move(33.02, 165.1);
  assert.ok(mover.picture(window.pane));
  move(30.48, 165.1), click(45.72, 165.1), await soon();
  assert.equal(window.added().length, 2);
});

test("a click while the app is still at work is for the next one", async () => {
  const window = new Window(), { mover, click, move } = await placing(window);
  window.slow = true;
  click(30.48, 165.1);
  assert.equal(mover.holds(window.pane), true);
  move(40.64, 165.1), click(45.72, 165.1);
  window.slow = false, window.finish!(), await soon();
  assert.deepEqual(window.places(), [["R10", 30.48, 165.1], ["R11", 45.72, 165.1]]);
  // Without one it is where the pointer went meanwhile.
  window.slow = true;
  click(60.96, 165.1), move(76.2, 165.1);
  window.slow = false, window.finish!(), await soon();
  assert.deepEqual([window.added().length, mover.picture(window.pane)!.by], [3, [76.2 - R.at![0], 165.1 - R.at![1]].map(plain)]);
});

test("the next one is turned and mirrored as the one before", async () => {
  const { window, mover, click } = await placing();
  await mover.turn(90);
  click(30.48, 165.1), await soon();
  click(45.72, 165.1), await soon();
  await mover.turn(90);
  click(60.96, 165.1), await soon();
  const first = R.angle ?? 0;
  assert.deepEqual(window.added().map((p) => p.angle), [90, 90, 180].map((a) => (first + a) % 360));
  await mover.mirror(false);
  click(76.2, 165.1), await soon();
  click(91.44, 165.1), await soon();
  assert.deepEqual(window.did.slice(-2).map(({ acts: [a] }) => ("paste" in a! ? a.paste.steps.map((s) => Object.keys(s)[0]) : [])), [["turn", "turn", "mirror", "move"], ["turn", "turn", "mirror", "move"]]);
  assert.deepEqual(window.places().slice(-2), [["R13", 76.2, 165.1], ["R14", 91.44, 165.1]]);
});

test("a turned part goes where the click is, also if it is made somewhere else than the one before", async () => {
  const window = new Window(), far = gone(R, [{ move: [50.8, 25.4] }]);
  let n = 10;
  const { mover, click } = await placing(window, R, async () => [window.copy(n++ % 2 ? R : far, `R${n}`)]);
  await mover.turn(90);
  for (const x of [30.48, 45.72, 60.96]) click(x, 165.1), await soon();
  assert.deepEqual(window.places(), [["R10", 30.48, 165.1], ["R11", 45.72, 165.1], ["R12", 60.96, 165.1]]);
});

test("Escape lets go, and the last one that was placed is selected", async () => {
  const { window, mover, click } = await placing();
  click(30.48, 165.1), await soon();
  click(45.72, 165.1), await soon();
  assert.equal(mover.stepBack(), true);
  assert.deepEqual([window.selection.map((s) => s.key), window.hanging, window.says, window.carrying, mover.holds()], [["R11"], null, "", false, false]);
  assert.equal(window.added().length, 2);
  assert.equal(mover.stepBack(), false, "there is nothing more to go back from");
});

test("Escape before the first click places nothing and leaves the selection alone", async () => {
  const window = new Window();
  window.selection = [thing(C1)];
  const { mover } = await placing(window);
  assert.equal(mover.letGo(), true);
  assert.deepEqual([window.did, window.selection, window.hanging], [[], [thing(C1)], null]);
});

test("Escape while the app is at work keeps what was placed, and ends it", async () => {
  const window = new Window(), { mover, click } = await placing(window);
  window.slow = true;
  click(30.48, 165.1);
  assert.equal(mover.letGo(), true);
  window.slow = false, window.finish!(), await soon();
  assert.deepEqual([window.places(), window.selection.map((s) => s.key), window.hanging, mover.holds()], [[["R10", 30.48, 165.1]], ["R10"], null, false]);
});

test("it ends when there is no next one, when that can't be made, and when the app refuses", async () => {
  const last = await placing(new Window(), R, async () => null);
  last.click(30.48, 165.1), await soon();
  assert.deepEqual([last.window.hanging, last.window.selection.map((s) => s.key), last.window.notices], [null, ["R10"], []]);
  const broken = await placing(new Window(), R, () => Promise.reject(new Error("There is no U9 any more.")));
  broken.click(30.48, 165.1), await soon();
  assert.deepEqual([broken.window.hanging, broken.window.selection.map((s) => s.key), broken.window.notices], [null, ["R10"], ["Error: There is no U9 any more."]]);
  const window = new Window(), refused = await placing(window);
  window.refuses = true;
  refused.click(30.48, 165.1), await soon();
  assert.deepEqual([window.hanging, window.selection, window.carrying], [null, [], false]);
});

test("it ends with another tab, another sheet and another edit", async () => {
  const a = await placing();
  a.window.tab = "two";
  assert.deepEqual([a.mover.holds(), a.window.hanging], [false, null]);
  const b = await placing();
  b.window.pane.doc = project.sheets[1]!;
  assert.equal(b.mover.holds(), false);
  const c = await placing();
  c.click(30.48, 165.1), await soon();
  await c.mover.settle();
  assert.deepEqual([c.mover.holds(), c.window.added().length], [false, 1]);
  // Also if the tab changes while the app is at work.
  const window = new Window(), d = await placing(window);
  window.slow = true;
  d.click(30.48, 165.1);
  window.tab = "two", window.slow = false, window.finish!(), await soon();
  assert.deepEqual([d.mover.holds(), window.hanging, window.selection], [false, null, []]);
});

test("where a pin would be connected is marked before the click", async () => {
  const { window, mover, move, click } = await placing(), pin = jointOf(C1), own = jointOf(R), to: Point = [pin[0] + R.at![0] - own[0], pin[1] + R.at![1] - own[1]];
  move(to[0] + 50.8, to[1] + 101.6);
  assert.deepEqual(mover.picture(window.pane)!.touching, []);
  move(...to);
  assert.deepEqual(mover.picture(window.pane)!.touching.filter((p) => p.join() === pin.join()), [pin]);
  // Not again for the one after it, which hangs in the same place.
  click(...to), await soon();
  assert.equal(mover.picture(window.pane), null);
});

test("another one can hang there instead, in the same place and turned the same", async () => {
  const { window, mover, move, click } = await placing();
  await mover.turn(90);
  move(30.48, 165.1);
  const { by } = mover.picture(window.pane)!;
  mover.holdOthers([window.copy(R, "U1C")]);
  assert.deepEqual([mover.picture(window.pane)!.by, window.says, mover.held().map((p) => p.ref)], [by, "Place U1C", ["U1C"]]);
  click(30.48, 165.1), await soon();
  assert.deepEqual([window.places(), window.added()[0]!.angle], [[["U1C", 30.48, 165.1]], ((R.angle ?? 0) + 90) % 360]);
});

test("on the back of the board it turns as it is seen, wherever something is selected", async () => {
  const window = new Window(board), part = partOf([board], "R1"), other = new View(sheet);
  window.pane.view.flipped = true;
  // What is selected is in the schematic.
  window.selected = () => ({ pane: other, selection: [thing(C1)] });
  const { mover, click } = await placing(window, part);
  await mover.turn(90);
  click(30.48, 165.1), await soon();
  const [act] = window.did[0]!.acts;
  assert.deepEqual("paste" in act! && act.paste.steps[0], { turn: { about: part.at, by: -90 } });
});

test("things go to the other side only on a board, and are mirrored only on a sheet", async () => {
  const onBoard = await placing(new Window(board), partOf([board], "R1")), onSheet = await placing();
  await onBoard.mover.mirror(false), await onSheet.mover.flipOver();
  for (const p of [onBoard, onSheet]) p.click(30.48, 165.1), await soon();
  await onBoard.mover.flipOver(), await onSheet.mover.mirror(true);
  for (const p of [onBoard, onSheet]) p.click(45.72, 165.1), await soon();
  const steps = (w: Window) => w.did.map(({ acts: [a] }) => ("paste" in a! ? a.paste.steps.flatMap((s) => ("mirror" in s ? [s.mirror.down] : [])) : []));
  assert.deepEqual([steps(onBoard.window), steps(onSheet.window)], [[[], [false]], [[], [true]]]);
});

test("pasting puts all copies down with one click, and ends there", async () => {
  const window = new Window(), mover = new Mover(window), copies = [0, 1, 2].map((n) => window.copy(R, `R${n + 5}`, { steps: [{ move: [n * 10.16, 0] }] }));
  await mover.hold(window.pane, copies, at(30.48, 165.1));
  mover.putDown(window.pane, at(30.48, 165.1)), await soon();
  assert.deepEqual([window.places(), window.did.map((d) => d.name), window.selection.length, mover.holds()], [[["R5", 30.48, 165.1], ["R6", 40.64, 165.1], ["R7", 50.8, 165.1]], ["Paste R5, 3 times"], 3, false]);
});

/** C1 is selected. */
function withC1() {
  const window = new Window(), mover = new Mover(window);
  window.selection = [thing(C1)];
  return { window, mover };
}

test("what is moved goes with its wires, and Escape leaves it where it was", async () => {
  const { window, mover } = withC1(), [x, y] = C1.at!;
  mover.take(true, () => at(x, y));
  assert.equal(window.says, "Move C1");
  mover.carryTo(window.pane, at(x + 2.54, y));
  assert.ok(window.pane.without.has(C1) && mover.picture(window.pane)!.followed!.lines.length + mover.picture(window.pane)!.followed!.added.length > 0);
  assert.equal(mover.letGo(), true);
  assert.deepEqual([window.did, window.pane.without.size, window.carrying], [[], 0, false]);
  mover.take(true, () => at(x, y));
  mover.putDown(window.pane, at(x + 2.54, y)), await soon();
  const [first, ...rest] = window.did[0]!.acts;
  assert.deepEqual(first, { place: { ids: "place" in first! ? first.place.ids : [], steps: [{ move: [2.54, 0] }] } });
  assert.ok("place" in first && first.place.ids.includes(C1.id) && rest.length, "its wires are changed too");
  assert.deepEqual(window.pane.doc!.pieces.get(C1.id)!.at, [plain(x + 2.54), y]);
});

test("what is dragged is put down where the button is let go", async () => {
  const { window, mover } = withC1(), [x, y] = C1.at!, drag = mover.dragging(window.pane, [C1], at(x, y))!;
  drag.move(at(x + 1.27, y)), drag.move(at(x + 5.08, y)), drag.end(at(x + 5.08, y + 1.27)), await soon();
  assert.deepEqual([window.pane.doc!.pieces.get(C1.id)!.at, window.did.length], [[x + 5.08, y + 1.27].map(plain), 1]);
  // Let go where it was, nothing has changed.
  const again = new Window(), still = new Mover(again);
  still.dragging(again.pane, [C1], at(x, y))!.end(at(x, y)), await soon();
  assert.deepEqual([again.did, again.carrying], [[], false]);
});

test("arrow keys move by the grid, and all that come soon after each other are one edit", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const { window, mover } = withC1(), [x, y] = C1.at!;
  for (const way of [[1, 0], [1, 0], [0, -1]] as const) assert.equal(mover.nudge(...way), true), t.mock.timers.tick(NUDGED - 1);
  assert.equal(window.did.length, 0);
  t.mock.timers.tick(1), await soon();
  assert.deepEqual([window.did.length, window.pane.doc!.pieces.get(C1.id)!.at], [1, [x + 2.54, y - 1.27].map(plain)]);
  // Escape doesn't take them back, and another edit waits for them.
  mover.nudge(1, 0), mover.stepBack(), await soon();
  mover.nudge(1, 0), await mover.settle();
  assert.equal(window.did.length, 3);
  // With the back of the board in view, right is still right.
  const back = new Window(board), print = partOf([board], "R1"), other = new Mover(back);
  back.pane.view.flipped = true, back.selection = [thing(print)];
  other.nudge(1, 0), await other.settle();
  assert.equal(back.pane.doc!.pieces.get(print.id)!.at![0], plain(print.at![0] - 1.27));
});

test("arrow keys move what hangs on the pointer, which then waits for Enter", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const { window, mover, move } = await placing();
  move(30.48, 165.1), mover.nudge(2, 0), t.mock.timers.tick(NUDGED * 4), await soon();
  assert.equal(window.did.length, 0);
  mover.putHere(), await soon();
  assert.deepEqual(window.places(), [["R10", 33.02, 165.1]]);
});

test("what is locked stays, and nothing changes where nothing may be edited", async () => {
  const { window, mover } = withC1(), J1 = partOf([sheet], "J1");
  assert.deepEqual([mover.free([{ ...C1, locked: true }, J1]), window.notices.splice(0)], [[J1], ["C1 is locked, and stays where it is."]]);
  assert.deepEqual([mover.free([{ ...C1, locked: true }]), window.notices.splice(0)], [[], ["C1 is locked."]]);
  window.old = true;
  await mover.turn(90), await mover.remove();
  assert.deepEqual([window.did, window.notices.length], [[], 2]);
  [window.old, window.edits] = [false, false];
  await mover.turn(90), mover.take(true, () => null);
  assert.deepEqual([window.did, mover.nudge(1, 0), mover.holds()], [[], false, false]);
});

test("what is deleted is gone, and nothing is selected then", async () => {
  const { window, mover } = withC1();
  await mover.remove();
  assert.deepEqual([window.did.map((d) => d.name), window.pane.doc!.pieces.has(C1.id), window.selection], [["Delete C1"], false, []]);
  // What hangs on the pointer isn't what is deleted, but it lets go.
  const held = await placing();
  await held.mover.remove();
  assert.deepEqual([held.window.did, held.mover.holds()], [[], false]);
});

test("what is typed in the details takes a thing there", async () => {
  const { window, mover } = withC1();
  await mover.putAt(window.pane, [C1], { x: 50.8, angle: 90 });
  const now = window.pane.doc!.pieces.get(C1.id)!;
  assert.deepEqual([now.at, now.angle], [[50.8, C1.at![1]], 90]);
  await mover.putAt(window.pane, [now], { x: 50.8 });
  assert.equal(window.did.length, 1, "it is there already");
});

test("while something is moved it shows which nets would become one", async () => {
  const { window, mover, move } = await placing(), vin = jointOf(C1), own = jointOf(R), other = R.items.filter((i) => i.joint).map((i) => i.joint!.map(plain) as Point).find((p) => p.join() !== own.join())!;
  // A part doesn't make one net of two, whatever its pins are on.
  move(vin[0] + R.at![0] - own[0], vin[1] + R.at![1] - own[1]);
  assert.deepEqual([mover.picture(window.pane)!.clash, other.length], [[], 2]);
  // A supply on the other net does.
  const gnd = [...sheet.pieces.values()].find((p) => p.kind === "symbol" && !p.ref)!, tip = jointOf(gnd), held = await placing(new Window(), gnd);
  held.move(vin[0] + gnd.at![0] - tip[0], vin[1] + gnd.at![1] - tip[1]);
  const on = held.mover.picture(held.window.pane)!.clash;
  assert.deepEqual(on, ["GND", "VIN"]);
  held.move(30.48, 165.1);
  assert.deepEqual(held.mover.picture(held.window.pane)!.clash, []);
});

test("a corner of a wire can be dragged, and is one edit", async () => {
  const window = new Window(), mover = new Mover(window), { pane } = window, wiring = wiringOf(sheet), wires = [...sheet.pieces.values()].filter((p) => p.kind === "wire");
  const [corner, wire] = wires.flatMap((w) => w.items[0]!.points!.map((p) => [cornerAt(wiring, p, 0.1), w] as const)).find(([p]) => p && wiring.at(p).ends.length === 2)! as [Point, Piece];
  const hold = (p: Point, first?: Piece) => mover.draggingCorner(pane, at(...p), first);
  hold(corner, wire)!.cancel();
  assert.deepEqual([window.did, mover.holds()], [[], false]);
  const drag = hold(corner, wire)!;
  assert.equal(window.says, "Move a Corner");
  drag.end(at(corner[0] + 2.54, corner[1] + 2.54)), await soon();
  assert.deepEqual([window.did.length, window.did[0]!.name, mover.holds()], [1, "Move a Corner", false]);
  assert.ok(window.did[0]!.acts.every((a) => !("place" in a)) && window.did[0]!.acts.some((a) => "points" in a));

  pane.doc = sheet;
  // What lies over it is meant, and so is all that is selected.
  const other = wires.find((w) => !wiring.at(corner).ends.some((l) => l.from === w))!;
  assert.deepEqual([hold(corner, C1), hold(corner), hold(jointOf(C1), wire)], [null, null, null]);
  window.select([thing(wire), thing(other)], pane);
  assert.equal(hold(corner, wire), null);
  window.select([thing(other)], pane);
  hold(corner, wire)!.cancel();
  const onBoard = new Window(board);
  assert.equal(new Mover(onBoard).draggingCorner(onBoard.pane, at(0, 0), wire), null);
});

/** Places where a wire ends, by the side on which there is room. */
const free = new Map([...wiringOf(sheet).things].filter(isLine).flatMap((l) => l.ends).map((p): [number, Point] => [freeSide(wiringOf(sheet), p) ?? -1, p]));
const label = [...sheet.pieces.values()].find((p) => p.kind === "label")!;
/** How far each that was placed was turned. */
const turnsOf = (w: Window) => w.did.map((d) => d.acts.flatMap((a) => ("paste" in a ? a.paste.steps : [])).reduce((sum, s) => sum + ("turn" in s ? s.turn.by : 0), 0));
async function labelling(more: Partial<Copy>) {
  const window = new Window(), copies = () => [window.copy({ ...label, angle: 0 }, undefined, more)], mover = new Mover<string, View>(window);
  await mover.hold(window.pane, copies(), null, "Place", async () => copies());
  return { window, mover, click: async (p: Point) => (mover.putDown(window.pane, at(...p)), await soon()) };
}

test("a label turns away from the wire that it is put on, and a turn by hand stays", async () => {
  const sides = [180, 0, 90, 270].filter((s) => free.has(s)), { window, mover, click } = await labelling({ faces: "away" });
  assert.ok(sides.length >= 2, `${[...free.keys()]}`);
  for (const s of sides) await click(free.get(s)!);
  assert.deepEqual(turnsOf(window), sides);
  // Where nothing is it stays as it was.
  await click([20.32, 20.32]);
  assert.equal(turnsOf(window).at(-1), sides.at(-1));
  await mover.turn(90);
  for (const s of sides) await click(free.get(s)!);
  assert.deepEqual(turnsOf(window).slice(-sides.length), sides.map(() => sides.at(-1)! + 90), "the user wants it like that");
});

test("what faces nothing hangs as it is", async () => {
  const { window, click } = await labelling({});
  for (const p of free.values()) await click(p);
  assert.deepEqual(new Set(turnsOf(window)), new Set([0]));
});

test("what comes out of a bus is held where it is on the bus, and goes away from it", async () => {
  const window = new Window(), mover = new Mover<string, View>(window), line = (id: string, kind: string, ...points: Point[]): Piece => ({ id, kind, locked: false, items: [{ layer: kind === "bus" ? "Buses" : "Wires", x: 0, y: 0, points }] });
  const buses = [line("down", "bus", [254, 25.4], [254, 76.2]), line("across", "bus", [279.4, 50.8], [330.2, 50.8])];
  window.pane.doc = { ...sheet, pieces: new Map([...sheet.pieces, ...buses.map((b): [string, Piece] => [b.id, b])]) };
  const all = [{ ...label, id: "name", at: [2.54, 2.54] as Point, angle: 0, items: label.items.map((i) => ({ ...i, x: 2.54, y: 2.54, joint: undefined })) }, line("entry", "bus_entry", [0, 0], [2.54, 2.54]), line("wire", "wire", [2.54, 2.54], [7.62, 2.54])];
  const copy = (): Copy => ({ ...window.copy(label, undefined, { faces: "across", grip: [0, 0], name: "1 net, D0" }) }), one = copy();
  one.doc = { ...one.doc, pieces: new Map(all.map((p) => [p.id, p])) };
  window.texts.set(one.text, one.doc);
  const wiresAt = async (p: Point) => {
    await mover.hold(window.pane, [one], null, "Place");
    mover.putDown(window.pane, at(...p)), await soon();
    return window.added().filter((a) => a.kind === "wire").at(-1)!.items[0]!.points!.map((q) => q.map(plain));
  };
  assert.deepEqual(await wiresAt([254, 50.8]), [[256.54, 53.34], [261.62, 53.34]], "to the right of one that goes down");
  assert.deepEqual(await wiresAt([304.8, 50.8]), [[307.34, 48.26], [307.34, 43.18]], "and up from one that goes across");
  assert.deepEqual(await wiresAt([254, 25.4]), [[256.54, 27.94], [261.62, 27.94]], "at its end too, so that all entries are on it");
  assert.equal(window.did[0]!.name, "Place 1 net, D0");
});
