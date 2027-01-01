import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { test } from "node:test";
import { listed, together } from "./parts.ts";
import { Files, openProject, type Patch } from "./project.ts";

const file = fileURLToPath(new URL("../examples/night-light/night-light.kicad_pro", import.meta.url));
const folder = file.replace("night-light.kicad_pro", "");

test("the units, the footprint and the other use of a sheet belong together", async () => {
  const { board, sheets } = await openProject(file, readFile), docs = [...sheets, board!];
  const { refs, ids } = together(docs, "R2");
  assert.deepEqual([refs, ids.length], [["R1", "R2"], 3]); // one symbol and two footprints
  const buffer = together(docs, "U1");
  assert.deepEqual([buffer.refs, buffer.ids.length], [["U1"], 4]); // three units and a footprint
  assert.deepEqual(together(docs, "X9"), { refs: ["X9"], ids: [] });
  assert.deepEqual([listed(["R1"]), listed(["R1", "R2"]), listed(["R1", "R2", "R3"])], ["R1", "R1 and R2", "R1, R2 and R3"]);
});

/** KiCad puts each piece on lines of its own, with one tab. */
const pieces = (text: string) => text.slice(0, text.lastIndexOf(")")).split(/\n(?=\t\()/).slice(1);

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
  assert.deepEqual(after, expected);
  assert.notDeepEqual(after.sheets, before.sheets);
  assert.equal(reads.length, 4, "nothing is read again");
  // Taken out and put back.
  await files.patch([{ ...edit, insert: [] }], [[named, was.length - 1]]);
  await files.patch([{ ...edit, remove: 0, insert: [was[at]!] }], [[named, was.length]]);
  assert.deepEqual(await openProject(file, files), before);
  // It lost count, so it reads the file again.
  await files.patch([{ ...edit, insert: [] }], [[named, was.length]]);
  assert.deepEqual(await openProject(file, files), before);
  assert.equal(reads.length, 5);
});
