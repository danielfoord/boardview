// Reads the made-up board in examples/night-light, and compares with what KiCad says about it.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { test } from "node:test";
import { at } from "./pick.ts";
import { openProject, resolve, type Read } from "./project.ts";
import type { Doc, Item, Point } from "./types.ts";

const file = fileURLToPath(new URL("../examples/night-light/night-light.kicad_pro", import.meta.url));
const read: Read = (path) => readFile(path);
const { board, sheets, problems } = await openProject(file, read);
const part = (doc: Doc, ref: string) => doc.parts.find((p) => p.ref === ref)!;
const pad = (ref: string, num: string) => part(board!, ref).pads.find((p) => p.num === num)!;
/** From the corner of the board. */
const spot = (x: number, y: number): Point => [100 + x, 60 + y];
const NONE = new Set<string>();
/** What has a name. The pieces themselves are in select.test.ts. */
const keys = (doc: Doc, q: Point, hidden: ReadonlySet<string> = NONE, flipped = false) => at(doc, q, 0.2, { hidden, flipped }).filter((s) => s.type !== "item").map((s) => s.key);

test("everything is read", () => {
  assert.deepEqual(problems, []);
  assert.deepEqual(board!.parts.map((p) => p.ref), ["C1", "D1", "D2", "J1", "Q1", "Q2", "R1", "R2", "U1"]);
  assert.deepEqual(board!.nets, ["/DIM", "/Left/ANODE", "/Left/DRAIN", "/Left/GATE", "/Right/ANODE", "/Right/DRAIN", "/Right/GATE", "/VIN", "GND"]);
});

test("a sheet that is used twice is there twice, each with its own parts, page and nets", () => {
  assert.deepEqual(sheets.map((s) => [s.title, s.pageNumber, s.depth]), [["night-light", "1", 0], ["Left", "2", 1], ["Right", "3", 1]]);
  assert.deepEqual(sheets.map((s) => s.parts.map((p) => p.ref).join()), ["C1,J1,U1,U1,U1", "D1,Q1,R1", "D2,Q2,R2"]);
  const words = (s: Doc) => s.items.map((i) => i.str);
  assert.ok(words(sheets[2]!).includes("R2") && !words(sheets[2]!).includes("R1"), "the drawing says R2");
  assert.ok(words(sheets[2]!).includes("Id: 3/3"));
  assert.deepEqual(sheets[0]!.blocks!.map((b) => b.target), [sheets[1]!.path, sheets[2]!.path]);
  // Nets by the names of the board, so that one is found in both.
  assert.deepEqual(sheets[1]!.nets, ["/Left/ANODE", "/Left/DRAIN", "/Left/GATE", "/VIN", "GND"]);
  assert.deepEqual(sheets[2]!.nets, ["/Right/ANODE", "/Right/DRAIN", "/Right/GATE", "/VIN", "GND"]);
});

test("each part of the schematic is on the board", () => {
  const ids = new Map(board!.parts.map((p) => [p.ref, p.symbolId]));
  for (const s of sheets) for (const p of s.parts) assert.ok(s.parts.some((q) => q.ref === p.ref && q.symbolId === ids.get(p.ref)), p.ref);
});

test("the units of a part have their letters, and all their pins their nets", () => {
  const top = sheets[0]!;
  assert.deepEqual(top.items.filter((i) => i.reference && i.ref === "U1").map((i) => i.str).sort(), ["U1A", "U1B", "U1C"]);
  const pins = top.parts.filter((p) => p.ref === "U1").flatMap((p) => p.pads).map((p) => `${p.num} ${p.net}`);
  assert.deepEqual(pins.sort(), ["1 /DIM", "2 /Left/GATE", "3 /DIM", "4 /Right/GATE", "5 /VIN", "6 GND"]);
});

test("the copper of a pad can sit beside its hole", () => {
  const plug = pad("J1", "1");
  assert.deepEqual([plug.x - 100, plug.y - 60, plug.hole, plug.shift], [5, 9, 1, [0.7, 0]]);
  assert.deepEqual([pad("J1", "2").hole, pad("J1", "2").slot], [1.6, 0.9]);
  assert.deepEqual(keys(board!, spot(7.3, 9)), ["J1", "/VIN"]); // the far end of the copper
});

test("custom, trapezoid and chamfered pads have their own outline", () => {
  const box = (i: Item) => {
    const all = i.shapes!.flat(), x = all.map((p) => p[0]), y = all.map((p) => p[1]);
    return [Math.min(...x), Math.min(...y), Math.max(...x), Math.max(...y)].map((v) => Math.round(v * 100) / 100);
  };
  assert.deepEqual(box(pad("Q1", "3")), [-0.6, -2, 3.3, 2]);
  // As in KiCad's own plot: 3 mm wide at the bottom, 1 mm at the top.
  assert.deepEqual(pad("D1", "1").shapes, [[[-1.5, 1.5], [1.5, 1.5], [0.5, -1.5], [-0.5, -1.5]]]);
  const corner = pad("U1", "1").shapes!;
  assert.deepEqual(box(pad("U1", "1")), [-0.85, -0.4, 0.85, 0.4]);
  assert.ok(!corner[0]!.some(([x, y]) => x < -0.84 && y < -0.39), "the corner is cut");
  // In the gap between the arms of the custom pad there is none of it.
  assert.deepEqual(keys(board!, spot(29.3, 9.1), new Set(["F.SilkS", "F.Fab"])).includes("/Left/DRAIN"), false);
  assert.ok(keys(board!, spot(30.4, 8.5)).includes("/Left/DRAIN"));
});

test("a part is found before the tracks over it, and those by clicking again", () => {
  const from = part(board!, "R1");
  assert.equal(keys(board!, [from.x, from.y])[0], "R1");
  // C1 is on the back. From there it comes first.
  const c = part(board!, "C1");
  assert.equal(keys(board!, [c.x, c.y], NONE, true)[0], "C1");
  assert.ok(keys(board!, [c.x, c.y], NONE, false).includes("C1"));
  assert.ok(!keys(board!, [c.x, c.y], new Set(["B.Cu", "B.SilkS", "B.Fab", "F.SilkS"])).includes("C1"), "hidden with its side");
  // On a track with nothing else there: its net. Beside it: nothing.
  assert.deepEqual(keys(board!, spot(15, 4)), ["/VIN"]);
  assert.deepEqual(keys(board!, spot(13, 8)), []);
  assert.deepEqual(keys(board!, spot(23.6, 12)), ["GND"]); // a via
});

test("on a sheet a wire, a symbol and a sheet are found", () => {
  assert.deepEqual(keys(sheets[0]!, [110, 38.1]), ["/Left/GATE"]);
  assert.equal(keys(sheets[2]!, [76.2, 39.37])[0], "R2");
  assert.deepEqual(at(sheets[0]!, [150, 70], 0.2, { hidden: NONE }), [{ type: "item", key: sheets[0]!.blocks![1]!.uuid }]);
});

test("files that are missing or damaged are named, and the rest is shown", async () => {
  const without = (name: string, instead?: string): Read => async (path) => {
    if (!path.endsWith(name)) return readFile(path);
    if (instead === undefined) throw new Error("No such file or directory");
    return new TextEncoder().encode(instead);
  };
  const sheet = await openProject(file, without("channel.kicad_sch"));
  assert.deepEqual([sheet.sheets.length, sheet.board?.parts.length, sheet.problems.length], [1, 9, 2]);
  const only = await openProject(file, without(".kicad_pcb"));
  assert.deepEqual([only.sheets.length, only.board, only.problems], [3, null, []]);
  const broken = await openProject(file, without(".kicad_pcb", "(kicad_pcb (version 2"));
  assert.equal(broken.board, null);
  assert.match(broken.problems[0]!, /night-light\.kicad_pcb/);
  assert.equal(broken.sheets.length, 3);
});

test("hidden pins and names with a slash in them get the board's net", async () => {
  const changed: Read = async (path) => {
    let text = await readFile(path, "utf8");
    if (path.endsWith(".kicad_pcb")) text = text.replaceAll('"/DIM"', '"/DIM{slash}ON"');
    // The power pins of the buffer.
    if (path.endsWith("night-light.kicad_sch")) text = text.replace(/\(pin power_in line(?=\s+\(at 0 7\.62)/g, "(pin power_in line (hide yes)");
    return new TextEncoder().encode(text);
  };
  const { sheets, board } = await openProject(file, changed);
  assert.ok(board!.nets.includes("/DIM/ON"));
  const pins = new Map(sheets[0]!.parts.filter((p) => p.ref === "U1").flatMap((p) => p.pads).map((p) => [p.num, p.net]));
  assert.deepEqual([pins.get("1"), pins.get("5")], ["/DIM/ON", "/VIN"]);
});

test("a sheet inside itself ends", async () => {
  const text = await readFile(file.replace("night-light.kicad_pro", "night-light.kicad_sch"), "utf8");
  const self: Read = async (path) => (path.endsWith("channel.kicad_sch") ? new TextEncoder().encode(text) : readFile(path));
  assert.ok((await openProject(file, self)).sheets.length < 20);
});

test("sheets are looked for from the file that names them", () => {
  assert.equal(resolve("/a/b/", "c.kicad_sch"), "/a/b/c.kicad_sch");
  assert.equal(resolve("/a/b/", "../d/./c.kicad_sch"), "/a/d/c.kicad_sch");
  assert.equal(resolve("C:/a/", "x\\c.kicad_sch"), "C:/a/x/c.kicad_sch");
  assert.equal(resolve("/a/", "/e/c.kicad_sch"), "/e/c.kicad_sch");
});
