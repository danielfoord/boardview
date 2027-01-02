// Draws, drags and deletes wires and places labels at random on a sheet, with the page's own code for clicks and the library that writes the
// file, and keeps every state with what the page takes to be connected. It also takes all wires and labels off the examples and
// puts them there again. KiCad judges what comes of it: `referee.py --wires`.
//   node scripts/wires.mjs <the built example "referee"> <folder for the states> [seed]...
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { Drawer } from "../src/drawer.ts";
import { cornerAt, isLine, wiringOf } from "../src/follow.ts";
import { all, parse, val } from "../src/kiviewer/sexpr.js";
import { Labels } from "../src/labels.ts";
import { Mover } from "../src/mover.ts";
import { openProject, readPasted } from "../src/project.ts";
import { thing } from "../src/select.ts";
import { BENDS, groupsByName } from "../src/wires.ts";

Object.assign(globalThis, { Path2D: class { constructor() { return new Proxy({}, { get: () => () => {} }); } } });
const [program, to, ...seeds] = process.argv.slice(2), STEPS = 12, GRID = 1.27;
const example = fileURLToPath(new URL("../examples/night-light", import.meta.url)), name = "night-light";

function dice(seed) {
  let s = seed >>> 0;
  return (n) => ((s = (Math.imul(s, 1664525) + 1013904223) >>> 0) >>> 8) % n;
}

const pointer = ([x, y]) => ({ at: [x, y], tolerance: 0.5, reach: 0.5, shift: false, free: false });

/** A window without a page, on a copy of a project. Each edit is made by the library, and read again from the file. */
function windowOn(folder, home, project) {
  const pane = { doc: null, view: { x: 101.6, y: 76.2, flipped: false }, over: null, take() {}, draw() {} };
  const window = { pane, home, selection: [], did: "", sheet: 0, read: async () => (pane.doc = (window.project = await openProject(join(home, `${project}.kicad_pro`), (p) => readFile(p))).sheets[window.sheet]) };
  window.act = async (_, what, file, acts) => {
    window.busy = true;
    const edits = join(folder, "edits.json");
    writeFileSync(edits, JSON.stringify([{ file: file.split(/[\\/]/).pop(), acts }]));
    const done = spawnSync(program, [home, edits], { encoding: "utf8" });
    if (done.status !== 0) throw new Error(`${folder}, ${what}: ${done.stderr}`);
    window.did = what;
    await window.read();
    window.busy = false;
  };
  const desk = {
    front: () => 1, selected: () => window, select: (s) => (window.selection = s), canEdit: () => true, isOld: () => false, grid: () => ({ size: GRID, origin: [0, 0] }), hidden: () => new Set(),
    act: window.act, notice() {}, doing() {}, carries() {}, point() {}, pasting() {},
  };
  return Object.assign(window, { drawer: new Drawer(desk), mover: new Mover(desk) });
}
/** Labels one after the other, as the dialog for them has them hang on the pointer. */
async function labelling(window, label, counts) {
  const series = new Labels(label, counts, async (l) => {
    const done = spawnSync(program, ["--label", window.home, JSON.stringify(l), crypto.randomUUID()], { encoding: "utf8" });
    if (done.status !== 0) throw new Error(done.stderr);
    return done.stdout;
  });
  const copies = ({ text, name, faces }) => [{ text, name, faces, steps: [], doc: readPasted(text, window.pane.doc, window.project) }];
  await window.mover.hold(window.pane, copies(await series.first()), null, "Place", async () => copies(await series.next()));
}
const moment = () => new Promise((done) => setTimeout(done, 1));
/** Until what was clicked is there, and the next one hangs on the pointer. A second one in the same place isn't put there. */
async function put(window, at) {
  window.mover.putDown(window.pane, pointer(at));
  do await moment();
  while (window.busy);
  await moment();
}
const without = (doc, kinds) => [{ remove: { ids: [...doc.pieces.values()].filter((p) => kinds.test(p.kind)).map((p) => p.id) } }];

async function play(seed) {
  const folder = join(to, `${seed}`), home = join(folder, "now"), roll = dice(seed);
  rmSync(folder, { recursive: true, force: true });
  cpSync(example, home, { recursive: true });
  // Its schematic is a single sheet here, so that a net is what is on it.
  for (const f of ["night-light.kicad_pcb", "channel.kicad_sch"]) rmSync(join(home, f), { force: true });
  const window = windowOn(folder, home, name), { pane, drawer, mover } = window;
  let count = 0;
  await window.read();
  await window.act(1, "Leave out the other sheets", pane.doc.file, without(pane.doc, /^sheet$/));

  const keep = () => {
    const byNet = new Map();
    for (const { ref, pads } of pane.doc.parts) for (const { num, net } of pads) ((to) => byNet.set(to, [...(byNet.get(to) ?? []), `${ref}.${num}`]))(net ?? `${ref}.${num}`);
    const ours = (all) => all.map((pins) => [...new Set(pins)].sort().join(" ")).sort(), pins = groupsByName(pane.doc);
    assert.deepEqual(ours([...byNet.values()]), ours(pins), `${folder}, ${window.did}: what shows as a net is what is connected`);
    const state = join(folder, String(++count).padStart(3, "0"));
    mkdirSync(state, { recursive: true });
    for (const f of [`${name}.kicad_pro`, `${name}.kicad_sch`]) cpSync(join(home, f), join(state, f));
    writeFileSync(join(state, "connected.json"), JSON.stringify({ did: window.did, sheet: `${name}.kicad_sch`, pins }));
  };
  keep();
  while (count < STEPS) {
    const wiring = wiringOf(pane.doc), places = [...wiring.things].flatMap((t) => (isLine(t) ? t.ends : [t.at])), wires = [...pane.doc.pieces.values()].filter((p) => p.kind === "wire");
    const near = ([x, y]) => [x + (roll(25) - 12) * GRID, y + (roll(25) - 12) * GRID], some = (all) => all[roll(all.length)], kind = roll(15);
    window.did = "";
    if (kind < 6 || !wires.length) {
      drawer.bend = some(BENDS);
      if (roll(3) === 0) drawer.switchSide();
      const from = some(places);
      await drawer.click(pane, pointer(from));
      for (let n = roll(3); n-- && drawer.isDrawing(); ) await drawer.click(pane, pointer(near(from)));
      if (drawer.isDrawing()) await drawer.click(pane, pointer(roll(2) ? some(places) : near(from)));
      await drawer.finish();
    } else if (kind < 8) {
      const piece = some([...pane.doc.pieces.values()].filter((p) => p.kind === "wire" || p.kind === "symbol" || p.kind === "junction")), start = piece.at ?? piece.items[0].points[0];
      window.selection = [thing(piece)];
      const drag = mover.dragging(pane, [piece], pointer(start));
      drag.end(pointer([start[0] + (roll(9) - 4) * GRID, start[1] + (roll(9) - 4) * GRID]));
      await mover.settle();
    } else if (kind > 11) {
      // Some names are there already, and some go on with the next number.
      const names = [...new Set([...pane.doc.pieces.values()].flatMap((p) => (/label$/.test(p.kind) ? p.items[0].str : p.kind === "symbol" && !p.ref ? p.items.flatMap((i) => i.net ?? []) : [])))];
      await labelling(window, { reach: some(["sheet", "sheet", "all", "above"]), text: some([...names, "D0", "D1", "A/B"]), shape: "" }, roll(2) === 0);
      for (let n = 1 + roll(3); n--; ) await put(window, some(places));
      mover.letGo();
    } else if (kind < 10) {
      const wire = some(wires), [start] = wire.items[0].points, corner = cornerAt(wiring, start, 0.1), drag = corner && ((window.selection = []), mover.draggingCorner(pane, pointer(corner), wire));
      if (!drag) continue;
      drag.end(pointer([corner[0] + (roll(9) - 4) * GRID, corner[1] + (roll(9) - 4) * GRID]));
      await mover.settle();
    } else {
      window.selection = [thing(some(wires))];
      await mover.remove();
    }
    // Some change nothing, such as a wire that is there already.
    if (window.did) keep();
  }
  return count;
}

/** All wires, dots and no-connect marks of an example, drawn with clicks where they were. */
async function drawAgain(project) {
  const folder = join(to, project), home = join(folder, "again"), before = join(folder, "before");
  rmSync(folder, { recursive: true, force: true });
  for (const f of [home, before]) cpSync(fileURLToPath(new URL(`../examples/${project}`, import.meta.url)), f, { recursive: true });
  const window = windowOn(folder, home, project), { pane, drawer } = window, files = new Set();
  let lines = 0, labels = 0;
  const isLabel = (p) => /label$|^netclass_flag$/.test(p.kind), REACH = { label: "sheet", global_label: "all", hierarchical_label: "above", netclass_flag: "class" };
  const said = (pieces) => pieces.filter(isLabel).map((p) => [p.kind, p.angle, ...p.at.map((v) => v.toFixed(4)), ...p.items.flatMap((i) => i.str ?? [])].join(" ")).sort();
  for (; await window.read(); window.sheet++) {
    if (files.has(pane.doc.file)) continue;
    files.add(pane.doc.file);
    const was = [...pane.doc.pieces.values()], of = (kind, all = was) => all.filter((p) => p.kind === kind), dots = (all) => of("junction", all).map((p) => p.at.map((v) => v.toFixed(4)).join()).sort();
    if (of("bus").length) throw new Error(`${project}: buses can't be drawn yet`);
    await window.act(1, "Take all wires and labels off", pane.doc.file, without(pane.doc, /^(wire|junction|no_connect|.*label|netclass_flag)$/));
    drawer.bend = "free";
    for (const { items: [{ points: [a, b] }] } of of("wire")) {
      await drawer.click(pane, pointer(a)), await drawer.click(pane, pointer(b)), await drawer.finish();
      lines++;
    }
    for (const { at } of of("no_connect")) await drawer.mark(pane, pointer(at));
    const text = parse(readFileSync(join(before, pane.doc.file.split(/[\\/]/).pop()), "utf8")), shapes = new Map(Object.keys(REACH).flatMap((k) => all(text, k)).map((n) => [val(n, "uuid"), val(n, "shape") ?? ""]));
    for (const p of was.filter(isLabel)) {
      await labelling(window, { reach: REACH[p.kind], text: p.items.find((i) => i.str).str, shape: shapes.get(p.id) }, false);
      if (p.angle) await window.mover.turn(p.angle);
      await put(window, p.at);
      window.mover.letGo();
      labels++;
    }
    const now = [...pane.doc.pieces.values()];
    assert.deepEqual(said(now), said(was), `${pane.doc.file}: each label is as it was`);
    assert.deepEqual(dots(now), dots(was), `${pane.doc.file}: the dots are where KiCad had them`);
    assert.deepEqual([of("wire", now).length, of("no_connect", now).length], [of("wire").length, of("no_connect").length], pane.doc.file);
  }
  writeFileSync(join(home, "connected.json"), JSON.stringify({ did: "Put all wires and labels there again", sheet: `${project}.kicad_sch`, as: "../before" }));
  return [lines, labels];
}

const [counts, again] = await Promise.all([
  Promise.all((seeds.length ? seeds.map(Number) : [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]).map(play)),
  Promise.all(["night-light", "test-card"].map(drawAgain)),
]), sum = (all) => all.reduce((a, b) => a + b);
console.log(`${sum(counts)} states of a sheet on which wires were drawn, dragged and deleted and labels placed, and ${sum(again.map((a) => a[0]))} wires and ${sum(again.map((a) => a[1]))} labels of the examples put there again`);
