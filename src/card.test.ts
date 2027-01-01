// Pictures, tables, dimensions and pads by layer, on the made-up board in examples/test-card. KiCad wrote the files, so
// the text of each dimension in them, and its place, are KiCad's own.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { test } from "node:test";
import { cellText } from "./boxes.ts";
import { dimensionText, type Dimension } from "./dimension.ts";
import { all, get, parse, val, xy } from "./kiviewer/sexpr.js";
import { at } from "./pick.ts";
import { readPicture } from "./picture.ts";
import { openProject, type Read } from "./project.ts";
import type { Item, Point } from "./types.ts";

const file = fileURLToPath(new URL("../examples/test-card/test-card.kicad_pro", import.meta.url));
const { board, sheets, problems } = await openProject(file, (path) => readFile(path));
const sheet = sheets[0]!;
const round = (v: number, by = 1000) => Math.round(v * by) / by + 0;
/** From the corner of the board. */
const spot = (x: number, y: number): Point => [100 + x, 60 + y];
const text = (items: Item[], str: string) => items.find((i) => i.str === str)!;
/** The lines with one end or corner at a point. */
const from = (items: Item[], x: number, y: number) => items.filter((i) => i.points?.some((p) => Math.hypot(p[0] - x, p[1] - y) < 0.002));

test("the example is read whole", () => {
  assert.deepEqual(problems, []);
  assert.deepEqual([board!.parts.length, sheet.parts.length, board!.copper], [1, 1, ["F.Cu", "In1.Cu", "In2.Cu", "B.Cu"]]);
});

test("each dimension says what KiCad says, in the same place", async () => {
  const root = parse(await readFile(file.replace(".kicad_pro", ".kicad_pcb"), "utf8"));
  const dimensions = all(root, "dimension").filter((d: unknown[]) => get(d, "gr_text"));
  assert.equal(dimensions.length, 11);
  for (const d of dimensions) {
    const said = get(d, "gr_text"), [x, y] = xy(said);
    // The word can be in a table too.
    const item = board!.items.filter((i) => i.str === said[1]).sort((a, b) => Math.hypot(a.x - x!, a.y - y!) - Math.hypot(b.x - x!, b.y - y!))[0]!;
    assert.ok(item, `"${said[1]}" is drawn`);
    // KiCad writes six digits.
    assert.ok(Math.hypot(item.x - x!, item.y - y!) < 1e-4, `${said[1]}: ${item.x}, ${item.y} is not ${x}, ${y}`);
    const turned = ((((item.angle ?? 0) + (+get(said, "at")[3] || 0)) % 360) + 360) % 360;
    assert.ok(Math.min(turned, 360 - turned) < 1e-4, `${said[1]}: turned by ${item.angle}`);
    assert.equal(item.layer, val(d, "layer"));
  }
});

test("the value of a dimension follows its units, digits and zeroes", () => {
  const base: Dimension = {
    kind: "aligned", start: [0, 0], end: [25.4, 0], height: 1, upright: false, leader: 0, prefix: "", suffix: "", units: "mm", unitsFormat: 1, precision: 2,
    noZeroes: false, thickness: 0.1, arrow: 1, inward: false, position: 0, extension: 0, offset: 0, aligned: true, frame: 0,
  };
  const say = (more: Partial<Dimension>) => dimensionText({ ...base, ...more });
  assert.equal(say({}), "25.40 mm");
  assert.equal(say({ noZeroes: true, precision: 4 }), "25.4 mm");
  assert.equal(say({ noZeroes: true, end: [10, 0] }), "10 mm");
  assert.equal(say({ units: "in", precision: 7, unitsFormat: 2 }), "1.000 (in)");
  assert.equal(say({ units: "mils", precision: 7, unitsFormat: 0 }), "1000");
  assert.equal(say({ kind: "orthogonal", upright: true, end: [3, 4] }), "4.00 mm");
  assert.equal(say({ override: "as built", prefix: "<", suffix: ">" }), "<as built mm>");
});

test("the line of a dimension makes room for text in it, and its arrows are at its ends", () => {
  // The one in the middle of its line, from (117, 101) to (103, 101): 1.5 mm further down.
  const [a, b] = [from(board!.items, 117, 102.5), from(board!.items, 103, 102.5)];
  assert.deepEqual([a.length, b.length], [3, 3], "a piece of the line and two arrows");
  const inner = [...a, ...b].flatMap((i) => i.points!).map((p) => p[0]!).filter((x) => x > 105 && x < 115);
  assert.equal(inner.length, 2);
  const words = text(board!.items, "551.2 mils");
  assert.deepEqual([round(words.x), round(words.y)], [110, 102.5]);
});

test("a centre mark is a cross without text", () => {
  const cross = from(board!.items, 148, 73).concat(from(board!.items, 150, 71));
  assert.deepEqual(cross.map((i) => i.points!.map((p) => p.map((v) => round(v)))), [[[148, 69], [148, 73]], [[150, 71], [146, 71]]]);
});

test("cells that are covered by others are not drawn, and have no lines through them", () => {
  const items = board!.items.filter((i) => i.layer === "F.SilkS");
  assert.ok(text(items, "Inner"));
  assert.equal(items.filter((i) => i.str === "").length, 0);
  // Between the two rows that "Inner" covers there is a line only from the second column on.
  const [x, y] = spot(24, 26 + 3 * 2.4);
  const lines = items.filter((i) => i.points?.length === 2 && i.points.every((p) => Math.abs(p[1] - y) < 1e-6 && p[0] >= x - 1e-6 && p[0] < x + 17.6));
  assert.deepEqual(lines.flatMap((i) => i.points!.map((p) => round(p[0] - x))).sort((a, b) => a - b), [6.5, 12.5, 12.5, 17.5]);
  assert.ok(lines.every((i) => i.dash?.length));
});

test("a cell can say where it is and what another one says", () => {
  assert.ok(text(sheet.items, "A0 again") && text(sheet.items, "0, 2"));
  const cells = ["${CELL(1, 1)}", "${ADDR}", '${CELL("A0")}', "${ROW}/${COL}"].map((text) => ({ text }));
  assert.deepEqual(cells.map((_, i) => cellText(cells, 2, i)), ["1/1", "B0", "1/1", "1/1"]);
  assert.equal(cellText([{ text: '${CELL("A0")}' }], 1, 0), '${CELL("A0")}', "one that asks for itself ends");
});

test("text in a box goes on in the next line, with what variables say", () => {
  assert.ok(text(board!.items, "A box with\ntext that goes\non, by nobody\nin particular"));
  assert.ok(text(sheet.items, "A box with more text than fits\nin one line of it"));
  assert.equal(board!.items.find((i) => i.layer === "F.Fab" && i.str?.startsWith("J1"))!.str, "J1\nis\nHeader", "in a footprint");
});

test("a pad and a via have their own copper on each layer, and are still one pad", () => {
  const lands = (what: (i: Item) => boolean) => board!.items.filter(what).map((i) => `${i.side} ${i.w}x${i.h}`);
  assert.deepEqual(lands((i) => i.num === "1"), ["F.Cu 2x4", "In1.Cu 1.8x1.8", "In2.Cu 1.8x1.8", "B.Cu 3x3"]);
  assert.deepEqual(lands((i) => i.layer === "Vias" && i.x === 108), ["F.Cu 1.6x1.6", "In1.Cu 1x1", "In2.Cu 1x1", "B.Cu 2.2x2.2"]);
  assert.deepEqual(lands((i) => i.layer === "Vias" && i.x === 120), ["F.Cu 1.2x1.2", "In1.Cu 1.8x1.8", "In2.Cu 0.9x0.9", "B.Cu 1.4x1.4"]);
  assert.deepEqual(board!.parts[0]!.pads.map((p) => [p.num, p.net]), [["1", "IN"], ["2", "OUT"], ["3", "GND"]]);
  // 1 mm beside the via there is copper on the back only.
  const keys = (hidden: string[]) => at(board!, spot(8, 25), 0.01, { hidden: new Set(hidden) }).filter((s) => s.type === "net").map((s) => s.key);
  assert.deepEqual([keys([]), keys(["B.Cu"])], [["OUT"], []]);
});

test("pictures have the size that KiCad gives them", () => {
  const sizes = (items: Item[]) => items.filter((i) => i.picture).map((i) => [i.x, i.y, round(i.wide!, 10), round(i.high!, 10), i.picture!.ppi]).sort((a, b) => a[0]! - b[0]!);
  // The PNG with 96 pixels for each inch is 94 for KiCad, which counts in whole pixels for each centimetre.
  assert.deepEqual(sizes(sheet.items), [[45, 40, 37.8, 27, 94], [95, 40, 8.9, 6.4, 300], [140, 40, 29.6, 21.2, 72]]);
  assert.deepEqual(sizes(board!.items).map((s) => s[4]), [300, 94]);
});

test("what isn't a picture, or is too large, isn't shown but named", async () => {
  const png = (width: number, height: number) => {
    const b = Buffer.alloc(64);
    Buffer.from("89504e470d0a1a0a0000000d49484452", "hex").copy(b);
    b.writeUInt32BE(width, 16);
    b.writeUInt32BE(height, 20);
    return b.toString("base64");
  };
  assert.equal(readPicture([png(20, 10)]).width, 20);
  assert.equal(readPicture(["89 50 4e 47 0d 0a 1a 0a ", Buffer.from(png(20, 10), "base64").toString("hex").slice(16)], true).height, 10, "digits, as in old files");
  assert.throws(() => readPicture([png(100_000, 100_000)]), /too large/);
  assert.throws(() => readPicture(["A".repeat(50_000_000)]), /too large/);
  assert.throws(() => readPicture(["%%%"]), /damaged/);
  assert.throws(() => readPicture([btoa('<svg xmlns="http://www.w3.org/2000/svg"><image href="https://example.com/a.png"/></svg>')]), /not PNG, JPEG or GIF/);
  const gif = Buffer.concat([Buffer.from("GIF89a"), Buffer.from([0x2c, 1, 2, 0]), Buffer.alloc(8)]);
  const { type, width, height } = readPicture([gif.toString("base64")]);
  assert.deepEqual([type, width, height], ["image/gif", 300, 2]);
  const changed: Read = async (path) => {
    const text = await readFile(path, "utf8");
    return new TextEncoder().encode(path.endsWith("_sch") ? text.replace(/\(data\s+"[^"]*"/, '(data "Qk1CTUJN"') : text);
  };
  const p = await openProject(file, changed);
  assert.deepEqual(p.problems, ["test-card.kicad_sch: a picture is not PNG, JPEG or GIF, or damaged"]);
  assert.equal(p.sheets[0]!.items.filter((i) => i.picture).length, 2);
});

test("a table that KiCad has turned is drawn where it is", async () => {
  // KiCad counts the height of its cells from below then.
  const cell = (str: string, place: string, size: string) => `(table_cell "${str}" (at ${place}) (size ${size}) (margins 1 1 1 1) (span 1 1) (effects (font (size 1 1)) (justify left top)))`;
  const drawn = async (...cells: string[]) => {
    const text = `(kicad_sch (version 20260306) (paper "A4") (table (column_count 2) (border (external yes) (header no)) (separators (rows no) (cols yes)) (column_widths 18 24) (row_heights 8) (uuid "t") (cells ${cells.join(" ")})))`;
    const { sheets } = await openProject("/t/t.kicad_sch", async (path) => {
      if (!path.endsWith("sch")) throw new Error("No such file");
      return new TextEncoder().encode(text);
    });
    return sheets[0]!.items.map((i) => [i.str, i.x, i.y, i.angle, i.points]);
  };
  const turned = await drawn(cell("a", "82 58 90", "8 -18"), cell("b", "82 40 90", "8 -24"));
  assert.ok(turned.length > 4);
  assert.deepEqual(turned, await drawn(cell("a", "82 40 90", "8 18"), cell("b", "82 16 90", "8 24")));
});
