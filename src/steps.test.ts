// Moves, turns and mirrors, and what the app is asked to do for them.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { test } from "node:test";
import { placing } from "./acts.ts";
import { follow, spare, wiringOf } from "./follow.ts";
import { called } from "./kinds.ts";
import { openProject } from "./project.ts";
import { type Step, through } from "./steps.ts";
import type { Piece, Point } from "./types.ts";

const { sheets, board } = await openProject(fileURLToPath(new URL("../examples/night-light/night-light.kicad_pro", import.meta.url)), (path) => readFile(path));
const doc = sheets[0]!, piece = (ref: string) => [...doc.pieces.values()].find((p) => p.ref === ref)!;

test("a turn goes against the clock, and steps go one after the other", () => {
  const about: Point = [10, 10], turn = (by: number): Step => ({ turn: { about, by } });
  assert.deepEqual(through([turn(90)])([12, 10]), [10, 8]);
  assert.deepEqual(through([turn(-90)])([12, 10]), [10, 12]);
  assert.deepEqual(through([turn(37.5), turn(-37.5)])([12.345678, 3]), [12.345678, 3]);
  assert.deepEqual(through([{ mirror: { about, down: false } }])([12, 7]), [8, 7]);
  assert.deepEqual(through([{ mirror: { about, down: true } }])([12, 7]), [12, 13]);
  // Turned and then moved is another place than moved and then turned.
  assert.deepEqual(through([turn(90), { move: [5, 0] }])([12, 10]), [15, 8]);
  assert.deepEqual(through([{ move: [5, 0] }, turn(90)])([12, 10]), [10, 3]);
});

test("a wire follows with one corner, and leaves the pin the way the pin points", () => {
  const c1 = piece("C1"), steps: Step[] = [{ move: [12.7, 8.89] }];
  const { after: _, ...done } = follow(wiringOf(doc), new Set([c1]), through(steps));
  const [place, ...others] = placing(done, steps);
  assert.deepEqual(place, { place: { ids: [c1.id], steps } });
  // The pin at the bottom of the capacitor points down. No wire may come to it from above, over the capacitor.
  const bottom = through(steps)([c1.at![0], c1.at![1] + 3.81]), ends = [...done.lines, ...done.added].map((l) => l.ends).filter((e) => e.some((p) => Math.hypot(p[0] - bottom[0], p[1] - bottom[1]) < 1e-3));
  assert.ok(ends.length > 0 && ends.flat().every((p) => p[1] > bottom[1] - 1e-3), JSON.stringify(ends));
  // And the symbol of its ground points up.
  const ground = [...doc.pieces.values()].find((p) => p.kind === "symbol" && p.at![0] === 53.34 && !p.ref)!.at!;
  assert.ok([...done.lines, ...done.added].map((l) => l.ends).filter((e) => e.some((p) => Math.hypot(p[0] - ground[0], p[1] - ground[1]) < 1e-3)).flat().every((p) => p[1] < ground[1] + 1e-3));
  const text = others.flatMap((a) => ("add" in a ? a.add.pieces : [])).join("\n");
  assert.match(text, /^\(wire \(pts \(xy [\d.]+ [\d.]+\) \(xy [\d.]+ [\d.]+\)\) \(stroke \(width 0\) \(type default\)\) \(uuid "[\da-f-]{36}"\)\)$/m);
  // As many decimals as KiCad keeps, and no other way to write a number.
  assert.doesNotMatch(text.replace(/\(uuid [^)]*\)/g, ""), /\de-|\.\d{7,}/);
});

test("without its wires a part leaves them where they are", () => {
  const c1 = piece("C1"), done = follow(wiringOf(doc), new Set([c1]), ([x, y]) => [x + 12.7, y], false);
  assert.deepEqual([[...done.moved], done.lines, done.added, done.shifted, done.removed, done.junctions], [[c1], [], [], [], [], []]);
});

test("a dot goes when only two wires are left at it", () => {
  const all = wiringOf(doc), dot = [...doc.pieces.values()].find((p) => p.kind === "junction")!;
  const wires = [...all.at(dot.at!).ends].map((l) => l.from!);
  assert.equal(wires.length, 3);
  assert.deepEqual(spare(all, new Set(wires.slice(0, 1))), [dot]);
  assert.deepEqual(spare(all, new Set([piece("C1")])), []);
});

test("a change is called after what it is about", () => {
  const of = (kind: string) => [...board!.pieces.values()].filter((p) => p.kind === kind), parts = (...refs: string[]) => of("footprint").filter((p) => refs.includes(p.ref!));
  const names: [Piece[], string][] = [[parts("R1"), "R1"], [parts("R1", "R2"), "R1 and R2"], [of("footprint"), "9 Parts"], [of("segment").slice(0, 1), "Track"], [of("via"), "6 Vias"], [[...parts("R1"), ...of("via")], "7 Things"]];
  for (const [pieces, name] of names) assert.equal(called(pieces), name);
});
