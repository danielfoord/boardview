import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { test } from "node:test";
import { openProject } from "./project.ts";
import { columnsOf, common, filtered, fixed, nameOf, refsOf, type Row, rowsOf, sorted, valueOf, wrong } from "./table.ts";

const project = await openProject(fileURLToPath(new URL("../examples/night-light/night-light.kicad_pro", import.meta.url)), readFile);
const row = (ref: string, fields: Record<string, string> = {}, more: Partial<Row> = {}): Row => ({ ref, ids: [ref], refs: [ref], drawn: true, placed: true, fields: new Map(Object.entries({ Reference: ref, ...fields })), ...more });
const refs = (rows: Row[]) => rows.map((r) => r.ref).join(" ");

test("each part has one row, with the fields of its symbols and its footprint", () => {
  const rows = rowsOf(project, new Map()), r2 = rows.find((r) => r.ref === "R2")!;
  assert.equal(refs(sorted(rows, "Reference", false)), "C1 D1 D2 J1 Q1 Q2 R1 R2 U1");
  assert.deepEqual([r2.refs, r2.ids.length, r2.drawn, r2.placed], [["R1", "R2"], 3, true, true]);
  assert.deepEqual(["Value", "Footprint", "Power"].map((f) => valueOf(r2, f)), ["330", "lamp:R_1206", "0.25 W"]);
  assert.deepEqual(columnsOf(rows).slice(0, 5), ["Reference", "Value", "Footprint", "Datasheet", "Description"]);
  assert.ok(!columnsOf(rows).some((c) => c.startsWith("ki_")));
  assert.equal(refs(rowsOf(project, new Map(), new Set(["R2"]))), "R2");
});

test("what is in the file counts, and not what is drawn of it", () => {
  const [id] = rowsOf(project, new Map(), new Set(["R2"]))[0]!.ids;
  const [r2] = rowsOf(project, new Map([[id!, [["Value", "${OHMS}"], ["Footprint", ""], ["MPN", "x"]] as const]]), new Set(["R2"]));
  // The symbol has no footprint, whatever is on the board.
  assert.deepEqual(["Value", "MPN", "Power"].map((f) => valueOf(r2!, f)), ["${OHMS}", "x", "0.25 W"]);
  const board = rowsOf({ sheets: [], board: project.board }, new Map(), new Set(["R2"]))[0]!;
  assert.deepEqual([board.drawn, valueOf(board, "Footprint")], [false, "lamp:R_1206"]);
});

test("rows are found by words and put in order", () => {
  const rows = [row("R10", { Value: "10k", MPN: "B" }), row("R2", { Value: "4k7" }), row("C1", { Value: "10u", MPN: "A" })];
  assert.equal(refs(filtered(rows, "10 r")), "R10");
  assert.equal(refs(filtered(rows, "")), "R10 R2 C1");
  assert.equal(refs(sorted(rows, "Reference", false)), "C1 R2 R10");
  // Those without it are at the end either way.
  assert.deepEqual([refs(sorted(rows, "MPN", false)), refs(sorted(rows, "MPN", true))], ["C1 R10 R2", "R10 C1 R2"]);
  assert.deepEqual([common(["a", "a"]), common(["a", "b"]), common([])], ["a", null, null]);
});

test("it says what can't be right, and what can't be changed here", () => {
  const taken = new Set(["R1", "R2"]), one = [row("R1")], onBoard = [row("H1", {}, { drawn: false })];
  assert.equal(wrong("Reference", "R1", one, taken), undefined);
  assert.equal(wrong("Reference", "R3", one, taken), undefined);
  assert.equal(wrong("Reference", "R2", one, taken), "R2 is taken");
  assert.match(wrong("Reference", "3R", one, taken)!, /starts with a letter/);
  assert.match(wrong("Reference", "R", one, taken)!, /ends with a number/);
  assert.equal(wrong("Reference", "GND", onBoard, taken), undefined);
  assert.match(wrong("Reference", "R3", [row("R1"), row("R2")], taken)!, /of its own/);
  assert.match(wrong("Footprint", "R_0603", one, taken)!, /library and the name/);
  assert.equal(wrong("Footprint", "", one, taken), undefined);
  assert.deepEqual([fixed("Footprint", one), fixed("Value", onBoard)], [undefined, undefined]);
  assert.ok(fixed("Footprint", onBoard) && fixed("Reference", [row("R1"), row("R2")]));
});

test("a change is called after the parts it is made to", () => {
  const rows = ["R10", "R2", "R1", "C1"].map((r) => row(r));
  assert.equal(nameOf("MPN", refsOf(rows.slice(0, 3))), "MPN of R1, R2 and R10");
  assert.equal(nameOf("MPN", refsOf(rows)), "MPN of 4 Parts");
});
