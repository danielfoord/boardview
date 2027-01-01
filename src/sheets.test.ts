import assert from "node:assert/strict";
import { test } from "node:test";
import { openProject } from "./project.ts";
import { beside, pageChanges, type Paper, placeAt, usesOf } from "./sheets.ts";

const sheet = (id: string, page: string | null, inside = "") => `(kicad_sch (version 20260306) (uuid "${id}") (paper "A4") (lib_symbols)${inside}${page ? ` (sheet_instances (path "/" (page "${page}")))` : ""})`;
const box = (id: string, name: string, file: string, place: string, page: string) =>
  `(sheet (at 10 10) (size 20 20) (uuid "${id}") (property "Sheetname" "${name}" (at 10 10 0)) (property "Sheetfile" "${file}" (at 10 30 0)) (instances (project "lamp" (path "${place}" (page "${page}")))))`;
const opened = (files: Record<string, string>) => openProject("/lamp/lamp.kicad_pro", async (path) => {
  const text = files[path.slice("/lamp/".length)];
  if (text === undefined) throw new Error("No such file or directory");
  return new TextEncoder().encode(text);
});
const tops = (...files: string[]) => JSON.stringify({ schematic: { top_level_sheets: files.map((f) => ({ filename: `${f}.kicad_sch`, name: f.toUpperCase() })) } });

test("sheets are in the order of their pages, with more than one that is on no other", async () => {
  const { sheets, problems } = await opened({
    "lamp.kicad_pro": tops("a", "b", "c"),
    "a.kicad_sch": sheet("a", "10", box("2", "Late", "inner.kicad_sch", "/a", "12") + box("1", "Early", "inner.kicad_sch", "/a", "11")),
    "b.kicad_sch": sheet("b", "2"), "c.kicad_sch": sheet("c", null), "inner.kicad_sch": sheet("i", null),
  });
  assert.deepEqual(problems, []);
  assert.deepEqual(sheets.map((s) => [s.title, s.pageNumber, s.depth]), [["B", "2", 0], ["A", "10", 0], ["Early", "11", 1], ["Late", "12", 1], ["C", "5", 0]]);
  const words = (n: number) => sheets[n]!.items.map((i) => i.str);
  assert.ok(words(0).includes("Sheet: /B/") && words(2).includes("Sheet: /A/Early/"));
  assert.deepEqual(beside(sheets, sheets[0]!).map((s) => s.title), ["B", "A", "C"]);
  assert.deepEqual(beside(sheets, sheets[3]!).map((s) => s.title), ["Early", "Late"]);
  assert.deepEqual([usesOf(sheets, sheets[3]!), usesOf(sheets, sheets[0]!)], [2, 1]);
});

test("a new project is shown with nothing on it yet", async () => {
  const board = '(kicad_pcb (version 20260206) (paper "A3") (title_block (title "New")) (layers (0 "F.Cu" signal) (2 "B.Cu" signal)))';
  const { board: shown, sheets, problems } = await opened({ "lamp.kicad_pro": tops("lamp"), "lamp.kicad_sch": sheet("a", "1"), "lamp.kicad_pcb": board });
  assert.deepEqual([problems, sheets.length, shown!.parts.length], [[], 1, 0]);
  // As large as its page, which can be seen around it.
  assert.ok(Math.abs(shown!.box.w - 420) < 0.1 && shown!.layers.includes("Drawing sheet"));
  assert.ok(shown!.items.some((i) => i.str === "Title: New") && shown!.items.some((i) => i.str === "Size: A3"));
});

test("a sheet is put before the one whose upper half it is let go on", () => {
  const places = [{ top: 0, bottom: 20 }, { top: 20, bottom: 80 }];
  assert.deepEqual([-5, 9, 11, 49, 51, 900].map((y) => placeAt(places, y)), [0, 0, 1, 1, 2, 2]);
});

test("only what has changed is asked for, and on the others what is ticked", () => {
  const a4: Paper = { name: "A4", portrait: false, size: null }, a3 = { ...a4, name: "A3" };
  const before = { paper: a4, title: { title: "Lamp", rev: "1" } };
  assert.deepEqual(pageChanges("a", ["b"], before, { paper: a4, title: { title: "Lamp", rev: "1", date: "" } }, new Set()), []);
  assert.deepEqual(pageChanges("a", ["b"], before, { paper: a3, title: { title: "Lamp", rev: "", date: "" } }, new Set()), [{ file: "a", paper: a3, title: [["rev", ""]] }]);
  assert.deepEqual(pageChanges("a", ["b", "c"], before, before, new Set(["paper", "rev"])), ["b", "c"].map((file) => ({ file, paper: a4, title: [["rev", "1"]] })));
});
