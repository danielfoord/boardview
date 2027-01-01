// Selects in both examples what is in them, one by one, in boxes, and by what is joined.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { test } from "node:test";
import { joined } from "./joined.ts";
import { groupOf, nameOf } from "./kinds.ts";
import { type Box4, outlines, reach } from "./outline.ts";
import { at, everything, inArea, type Ways } from "./pick.ts";
import { openProject } from "./project.ts";
import { has, piecesOf, same, thing, toggled, withGroups } from "./select.ts";
import type { Doc, Piece, Point } from "./types.ts";

const open = (name: string) => openProject(fileURLToPath(new URL(`../examples/${name}/${name}.kicad_pro`, import.meta.url)), (path) => readFile(path));
const [night, card] = await Promise.all([open("night-light"), open("test-card")]);
const docs: Doc[] = [night, card].flatMap(({ board, sheets }) => [board!, ...sheets]);
const ALL: Ways = { hidden: new Set(), single: true };
const around = (b: Box4, more: number): Box4 => [b[0] - more, b[1] - more, b[2] + more, b[3] + more];
const kinds = (doc: Doc) => [...new Set([...doc.pieces.values()].map(nameOf))].sort();

/** Places on a piece: on its lines, in its areas, and on its texts. */
function spots(p: Piece): Point[] {
  return p.items.flatMap((i) => {
    if (i.str !== undefined || i.picture || i.w || i.noConnect) {
      const [left, top, right, bottom] = reach(outlines(i));
      return [[i.x + (i.shift?.[0] ?? 0), i.y + (i.shift?.[1] ?? 0)], [(left + right) / 2, (top + bottom) / 2]] as Point[];
    }
    return (i.points ?? []).slice(1).map((b, n): Point => [(i.points![n]![0] + b[0]) / 2, (i.points![n]![1] + b[1]) / 2]);
  });
}

test("everything that is drawn is from a piece of the file, but the border", () => {
  for (const doc of docs) for (const i of doc.items) assert.equal(!!i.from, i.layer !== "Drawing sheet", `${doc.name}: ${i.layer}`);
  assert.deepEqual(kinds(night.board!), ["Arc", "Circle", "Line", "Part", "Text", "Track", "Via", "Zone"]);
  assert.deepEqual(kinds(card.board!), ["Circle", "Dimension", "Part", "Picture", "Rectangle", "Table", "Text Box", "Track", "Via"]);
  assert.deepEqual(kinds(night.sheets[0]!), ["Junction", "Label", "Part", "Power Symbol", "Sheet", "Text", "Wire"]);
  assert.deepEqual(kinds(card.sheets[0]!), ["Global Label", "Part", "Picture", "Table", "Text Box"]);
});

test("each thing in both examples can be clicked, or is under what is found first", () => {
  for (const doc of docs)
    for (const p of doc.pieces.values()) assert.ok(spots(p).some((q) => has(at(doc, q, 0.1, ALL), thing(p))), `${doc.name}: ${nameOf(p)} ${p.id}`);
});

test("each thing in both examples can be selected in a box, whole or in part", () => {
  for (const doc of docs)
    for (const p of doc.pieces.values()) {
      const what = `${doc.name}: ${nameOf(p)} ${p.id}`, all = p.ref || p.kind === "symbol" || p.kind === "sheet" ? p.items.filter((i) => i.str === undefined) : p.items;
      const box = reach(all.flatMap(outlines)), [left, top, right, bottom] = box, middle = (left + right) / 2;
      assert.ok(has(inArea(doc, around(box, 0.01), false, ALL), thing(p)), `${what} is inside`);
      assert.ok(!has(inArea(doc, [left - 1, top - 1, middle, bottom + 1], false, ALL), thing(p)), `${what} isn't inside half of it`);
      assert.ok(has(inArea(doc, [left - 1, top - 1, middle, bottom + 1], true, ALL), thing(p)), `${what} is touched`);
      assert.ok(!has(inArea(doc, [right + 0.01, top, right + 1, bottom], true, ALL), thing(p)), `${what} isn't touched beside it`);
    }
});

test("only what can be selected is found, and nothing on a layer that is hidden", () => {
  const board = night.board!, tracks = everything(board, { ...ALL, can: (p) => groupOf(p) === "track" });
  assert.equal(tracks.length, 34);
  assert.equal(everything(board, { ...ALL, hidden: new Set(["F.Cu"]), can: (p) => groupOf(p) === "track" }).length, 34 - [...board.pieces.values()].filter((p) => p.kind === "segment" && p.items[0]!.layer === "F.Cu").length);
  const r1 = board.parts.find((p) => p.ref === "R1")!;
  assert.ok(at(board, [r1.x, r1.y], 0.1, { ...ALL, can: (p) => !p.ref }).every((s) => s.key !== "R1"));
  assert.equal(everything(board, ALL).length, board.pieces.size);
});

test("a single track comes first for who edits, and its net for who looks", () => {
  const q: Point = [115, 64], [first, second] = at(night.board!, q, 0.2, ALL);
  assert.deepEqual([first!.type, second], ["item", { type: "net", key: "/VIN" }]);
  assert.deepEqual(at(night.board!, q, 0.2, { ...ALL, single: false })[0], { type: "net", key: "/VIN" });
});

test("a symbol is one unit of a part, and the part is found on the board", () => {
  const [top] = night.sheets, units = [...top!.pieces.values()].filter((p) => p.ref === "U1");
  assert.equal(units.length, 3);
  assert.deepEqual(piecesOf(top!, [thing(units[1]!)]), [units[1]]);
  assert.deepEqual(piecesOf(night.board!, [thing(units[1]!)]).map((p) => p.ref), ["U1"]);
  assert.equal(piecesOf(top!, [{ type: "ref", key: "U1" }]).length, 3);
  // The same symbol is R1 on one use of the sheet and R2 on the other.
  const [, left, right] = night.sheets, r1 = thing([...left!.pieces.values()].find((p) => p.ref === "R1")!);
  assert.deepEqual([piecesOf(left!, [r1]).length, piecesOf(right!, [r1]).length], [1, 0]);
});

test("adding what is there takes it away", () => {
  const [a, b, c] = ["a", "b", "c"].map((key) => ({ type: "item" as const, key }));
  assert.deepEqual(toggled([a!], [b!]), [a, b]);
  assert.deepEqual(toggled([a!, b!], [b!]), [a]);
  assert.deepEqual(toggled([a!], [a!, c!]), [a, c]);
  assert.ok(!same(a!, { ...a!, id: "x" }));
});

test("what is joined goes as far as the next pads, and of a net it is everything", () => {
  const board = night.board!, net = (s: { key: string }) => board.pieces.get(s.key)!.items[0]!.net;
  const track = [...board.pieces.values()].find((p) => p.kind === "segment" && p.items[0]!.net === "/Left/GATE")!;
  const gate = joined(board, [thing(track)]);
  assert.equal(gate.length, [...board.pieces.values()].filter((p) => !p.ref && p.items[0]!.net === "/Left/GATE").length);
  const of = (name: string) => [...board.pieces.values()].filter((p) => !p.ref && p.kind !== "zone" && p.items[0]!.net === name);
  const all = joined(board, [{ type: "net", key: "/VIN" }]);
  assert.deepEqual([all.length, new Set(all.map(net)).size], [of("/VIN").length, 1]);
  const some = of("/VIN").map((p) => joined(board, [thing(p)]).length);
  assert.ok(Math.max(...some) <= all.length);
  // Through a junction, but not where wires only cross.
  const [top] = night.sheets, wire = [...top!.pieces.values()].find((p) => p.kind === "wire" && p.items[0]!.net === "GND")!;
  assert.ok(joined(top!, [thing(wire)]).every((s) => top!.pieces.get(s.key)!.items[0]!.net === "GND"));
});

test("a member of a group stands for all of it, and a group in a group too", async () => {
  const text = (n: number) => `(gr_text "${n}" (at ${n} 0) (layer "F.SilkS") (uuid "${n}") (effects (font (size 1 1) (thickness 0.1))))`;
  const file = `(kicad_pcb (layers (0 "F.Cu" signal)) ${[1, 2, 3, 4].map(text).join("")} (group "in" (uuid "a") (members "1" "2")) (group "out" (uuid "b") (members "a" "3" "gone")))`;
  const { board } = await openProject("/g/g.kicad_pro", async (path) => {
    if (!path.endsWith("pcb")) throw new Error("No such file");
    return new TextEncoder().encode(file);
  });
  const item = (key: string) => ({ type: "item" as const, key });
  assert.deepEqual(withGroups(board!, [item("2"), item("4")]).map((s) => s.key).sort(), ["1", "2", "3", "4"]);
  assert.deepEqual(withGroups(board!, [item("4")]), [item("4")]);
});

test("a track with a tuned length is chosen whole", async () => {
  const track = (n: number) => `(segment (start ${n} 0) (end ${n + 1} 0) (width 0.2) (layer "F.Cu") (net "A") (uuid "${n}"))`;
  const file = `(kicad_pcb (layers (0 "F.Cu" signal)) ${[1, 2, 3].map(track).join("")} (generated (uuid "g") (type tuning_pattern) (name "Tuning Pattern") (layer "F.Cu") (members "1" "2")))`;
  const { board } = await openProject("/g/g.kicad_pro", async (path) => {
    if (!path.endsWith("pcb")) throw new Error("No such file");
    return new TextEncoder().encode(file);
  });
  const item = (key: string) => ({ type: "item" as const, key });
  assert.deepEqual(withGroups(board!, [item("2")]).map((s) => s.key).sort(), ["1", "2"]);
  assert.deepEqual(withGroups(board!, [item("3")]), [item("3")]);
});
