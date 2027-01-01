import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { test } from "node:test";
import { anchorAt } from "./grid.ts";
import { groups, listed, renamed } from "./parts.ts";
import { at } from "./pick.ts";
import { Files, openProject, type Patch, type Project } from "./project.ts";
import type { Doc, Point } from "./types.ts";

const file = fileURLToPath(new URL("../examples/night-light/night-light.kicad_pro", import.meta.url));
const folder = file.replace("night-light.kicad_pro", "");

test("the units, the footprint and the other use of a sheet belong together", async () => {
  const { board, sheets } = await openProject(file, readFile), docs = [...sheets, board!];
  const all = groups(docs), r2 = all.get("R2")!, buffer = all.get("U1")!;
  assert.deepEqual([r2.refs, r2.ids.length], [["R1", "R2"], 3]); // one symbol and two footprints
  assert.deepEqual([buffer.refs, buffer.ids.length], [["U1"], 4]); // three units and a footprint
  assert.equal(all.get("R1"), r2);
  assert.deepEqual([listed(["R1"]), listed(["R1", "R2"]), listed(["R1", "R2", "R3"])], ["R1", "R1 and R2", "R1, R2 and R3"]);
});

test("a part with another reference is still selected", async () => {
  const { board, sheets } = await openProject(file, readFile), before = [...sheets, board!];
  const after = before.map((d) => ({ ...d, parts: d.parts.map((p) => (p.ref === "R2" ? { ...p, ref: "R12" } : p)) }));
  const selection = ["R1", "R2"].map((key) => ({ type: "ref", key }) as const);
  // Both are the same symbol, on two sheets.
  assert.deepEqual(renamed(before, after, selection).map((s) => s.key), ["R1", "R12"]);
  assert.deepEqual(renamed(after, before, [{ type: "ref", key: "R12", id: "x" }]), [{ type: "ref", key: "R2", id: "x" }]);
  assert.deepEqual(renamed(before, [], selection), selection);
});

/** KiCad puts each piece on lines of its own, with one tab. */
const pieces = (text: string) => text.slice(0, text.lastIndexOf(")")).split(/\n(?=\t\()/).slice(1);

/** Which pieces of a board can be used again is no part of it. */
function same(one: Project, other: Project): void {
  const plain = (p: Project) => ({ ...p, board: p.board && { ...p.board, origin: null } });
  assert.deepEqual(plain(one), plain(other));
}

test("an edit gives the same drawing as reading the changed file", async () => {
  // Files are known here by names with slashes. An edit can also have the system's, which has backslashes on Windows.
  const path = `${folder}channel.kicad_sch`.replaceAll("\\", "/"), named = path.replaceAll("/", "\\"), text = await readFile(path, "utf8"), was = pieces(text);
  const reads: string[] = [];
  const read = async (p: string) => (reads.push(p), readFile(p));
  const files = new Files(read), before = await openProject(file, files);
  const at = was.findIndex((p) => p.includes('"330"') && p.startsWith("\t(symbol")), now = was[at]!.replace('"330"', '"470"');
  const edit: Patch = { file: named, at, remove: 1, insert: [`\n${now}`] };
  await files.patch([edit], [[named, was.length]]);
  const after = await openProject(file, files);
  const expected = await openProject(file, async (p) => (p === path ? new TextEncoder().encode(text.replace(was[at]!, now)) : readFile(p)));
  same(after, expected);
  assert.notDeepEqual(after.sheets, before.sheets);
  assert.equal(reads.length, 4, "nothing is read again");
  // Taken out and put back.
  await files.patch([{ ...edit, insert: [] }], [[named, was.length - 1]]);
  await files.patch([{ ...edit, remove: 0, insert: [was[at]!] }], [[named, was.length]]);
  same(await openProject(file, files), before);
  // It lost count, so it reads the file again.
  await files.patch([{ ...edit, insert: [] }], [[named, was.length]]);
  same(await openProject(file, files), before);
  assert.equal(reads.length, 5);
});

test("whatever is edited, only that is made again, and it is as if all were", async () => {
  const board = `${folder}night-light.kicad_pcb`.replaceAll("\\", "/"), top = `${folder}night-light.kicad_sch`.replaceAll("\\", "/");
  const texts = new Map(await Promise.all([board, top].map(async (p) => [p, await readFile(p, "utf8")] as const)));
  const files = new Files((p) => readFile(p));
  let last = await openProject(file, files);
  const hidden = new Set<string>(), places: Point[] = Array.from({ length: 400 }, (_, n) => [100 + (n % 20) * 2, 60 + Math.floor(n / 20) * 1.4]);
  const found = (d: Doc) => places.map((q) => [at(d, q, 0.2, { hidden }), anchorAt(d, q, 1)?.at]);
  found(last.board!);
  /** Changes one piece of a file, or takes it out. */
  const edit = async (path: string, which: (piece: string) => boolean, change: (piece: string) => string | null) => {
    const text = texts.get(path)!, all = pieces(text), n = all.findIndex(which), to = change(all[n]!);
    assert.ok(n >= 0 && to !== all[n]);
    texts.set(path, text.replace(all[n]!, () => to ?? ""));
    await files.patch([{ file: path, at: n, remove: 1, insert: to === null ? [] : [to] }], [[path, all.length - (to === null ? 1 : 0)]]);
    const next = await openProject(file, files), fresh = await openProject(file, async (p) => (texts.has(p) ? new TextEncoder().encode(texts.get(p)) : readFile(p)));
    same(next, fresh);
    assert.deepEqual(found(next.board!), found(fresh.board!));
    const kept = [...next.board!.pieces.values()].filter((p) => last.board!.pieces.get(p.id) === p).length;
    const result = { other: next.board!.pieces.size - kept, sheets: next.sheets.filter((s) => !last.sheets.includes(s)).length };
    last = next;
    return result;
  };
  const is = (kind: string, has = "") => (p: string) => p.trimStart().startsWith(`(${kind}`) && p.includes(has);
  const moved = (p: string) => p.replace(/\(at [\d.]+/, "(at 117.5");
  assert.deepEqual(await edit(board, is("footprint", '"R1"'), moved), { other: 1, sheets: 0 });
  assert.deepEqual(await edit(board, is("segment"), () => null), { other: 0, sheets: 0 });
  // Its reference is on a sheet too, which gets its nets from there.
  assert.deepEqual(await edit(board, is("footprint", '"R2"'), () => null), { other: 0, sheets: 1 });
  assert.deepEqual(await edit(top, is("symbol", '"J1"'), moved), { other: 0, sheets: 1 });
  // What is about the whole board is in everything.
  const all = last.board!.pieces.size;
  assert.deepEqual(await edit(board, is("setup"), (p) => p.replace("(setup", "(setup (grid_origin 1 2)")), { other: all, sheets: 0 });
});
