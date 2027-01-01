// The grid, the places to snap to in both examples, and lengths as people write them.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { test } from "node:test";
import { anchorAt, inMillimetres, onGrid, SIZES, spacing, USUAL } from "./grid.ts";
import { openProject } from "./project.ts";
import type { Doc, Point } from "./types.ts";
import { between, length, nextUnit, parseLength } from "./units.ts";

const open = (name: string) => openProject(fileURLToPath(new URL(`../examples/${name}/${name}.kicad_pro`, import.meta.url)), (path) => readFile(path));
const [night, card] = await Promise.all([open("night-light"), open("test-card")]);
const docs: Doc[] = [night, card].flatMap(({ board, sheets }) => [board!, ...sheets]);

const six = (v: number) => Math.round(v * 1e6) / 1e6;
/** Where the pads and the pins are, as KiCad would write it. */
const ends = (doc: Doc): Point[] => doc.items.filter((i) => i.joint || i.w).map((i): Point => (i.joint ?? [i.x, i.y]).map(six) as Point);

test("a point goes to the closest one of the grid, without the noise of the sums", () => {
  assert.deepEqual(onGrid([100.07, 0.11], { size: 0.1, origin: [0, 0] }), [100.1, 0.1]);
  assert.deepEqual(onGrid([2.6, -2.6], { size: 1.27, origin: [0, 0] }), [2.54, -2.54]);
  assert.deepEqual(onGrid([10.3, 10.3], { size: 1, origin: [0.25, 0.5] }), [10.25, 10.5]);
});

test("a schematic starts at 1.27 mm, where KiCad's pins are", () => {
  const grid = { size: inMillimetres(SIZES.schematic[USUAL.schematic]!), origin: [0, 0] as Point };
  assert.equal(grid.size, 1.27);
  for (const at of ends(night.sheets[0]!)) assert.deepEqual(onGrid(at, grid), at);
});

test("dots that would be too close to tell apart are left out, and the others stay on the grid", () => {
  assert.deepEqual([spacing(0.5, 0.2), spacing(0.5, 0.6), spacing(0.5, 2), spacing(0.5, 4), spacing(0.01, 3)], [0.5, 1, 2.5, 5, 5]);
});

test("at any zoom a pin or a pad nearby is hit exactly", () => {
  let hit = 0;
  for (const doc of docs)
    for (const scale of [0.5, 3, 20, 120, 400])
      for (const [x, y] of ends(doc)) {
        // 4 points of the screen beside it, where 10 are near enough.
        const from: Point = [x + 2.4 / scale, y - 3.2 / scale], found = anchorAt(doc, from, 10 / scale)!;
        const far = Math.hypot(found.at[0] - from[0], found.at[1] - from[1]);
        // When zoomed out, there can be something that is even closer.
        assert.ok(far <= 4 / scale + 1e-6, `${doc.name} at ${scale}: ${x}, ${y}`);
        if (found.at[0] === x && found.at[1] === y) hit++;
        else assert.ok(far < 4 / scale, `${doc.name} at ${scale}: ${x}, ${y} became ${found.at}`);
      }
  assert.ok(hit > 300, String(hit));
});

test("ends, middles, corners and centres are found, and nothing in between", async () => {
  const text = `(kicad_pcb (layers (0 "F.Cu" signal) (44 "Edge.Cuts" user)) (setup (grid_origin 3 4))
    (gr_line (start 0 0) (end 10 0) (stroke (width 0.1)) (layer "Edge.Cuts") (uuid "line"))
    (gr_circle (center 30 30) (end 33 30) (stroke (width 0.1)) (layer "Edge.Cuts") (uuid "circle"))
    (gr_rect (start 50 50) (end 60 54) (stroke (width 0.1)) (layer "Edge.Cuts") (uuid "rect"))
    (segment (start 0 20) (end 4 20) (width 0.2) (layer "F.Cu") (net 0) (uuid "track"))
    (gr_text "A" (at 70 70) (layer "F.Cu") (uuid "text") (effects (font (size 1 1) (thickness 0.1)))))`;
  const { board } = await openProject("/g/g.kicad_pro", async (path) => {
    if (!path.endsWith("pcb")) throw new Error("No such file");
    return new TextEncoder().encode(text);
  });
  const near = (x: number, y: number) => anchorAt(board!, [x + 0.05, y + 0.05], 0.2)?.at;
  for (const at of [[0, 0], [5, 0], [10, 0], [30, 30], [50, 50], [60, 50], [55, 50], [60, 52], [2, 20], [4, 20], [70, 70]] as Point[]) assert.deepEqual(near(...at), at);
  for (const at of [[2, 0], [30 + 3 * Math.SQRT1_2, 30 + 3 * Math.SQRT1_2], [55, 52]] as Point[]) assert.equal(near(...at), undefined);
  assert.deepEqual(board!.grid, [3, 4]);
  // What is being moved isn't drawn to itself.
  assert.equal(anchorAt(board!, [5, 0], 0.2, (_, from) => from.id !== "line"), null);
});

test("lengths are written and read in each unit", () => {
  assert.deepEqual([length(1.27, "mm"), length(1.27, "mil"), length(1.27, "in")], ["1.270 mm", "50.0 mil", "0.0500 in"]);
  assert.equal(length(-0.00001, "mm"), "0.000 mm");
  assert.equal(between([1, 1], [4, 5], "mm"), "3.000, 4.000 · 5.000 mm");
  const read = ["1.27", "1,27", " 50 mil", "50mils", "0.05 in", '.05"', "-3 mm", "", "x", "1 2", "1e3"].map((t) => parseLength(t, "mm"));
  assert.deepEqual(read.map((v) => v && six(v)), [1.27, 1.27, 1.27, 1.27, 1.27, 1.27, -3, null, null, null, null]);
  assert.equal(six(parseLength("100", "mil")!), 2.54);
  assert.deepEqual([nextUnit("mm"), nextUnit("mil"), nextUnit("in")], ["mil", "in", "mm"]);
});
