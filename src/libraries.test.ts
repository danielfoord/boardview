import assert from "node:assert/strict";
import { test } from "node:test";
import { grouped, type Library, nameOf } from "./libraries.ts";

const library = (name: string, group: string, more: Partial<Library> = {}): Library => ({ name, what: "symbols", about: "", uri: `/${name}`, path: `/${name}`, table: "", group, mine: false, count: 1, problems: [], ...more });

test("libraries are in the groups that they come in, and found by all words", () => {
  const all = [library("lamp", "project"), library("parts", "user", { about: "Of the whole team" }), library("Device", "KiCad", { about: "Resistors and more" }), library("R", "KiCad", { what: "footprints" }), library("old", "user", { count: null, problems: ["There is no /old"] })];
  const names = (words: string) => grouped(all, "symbols", words).map(([title, l]) => [title, ...l.map((l) => l.name)]);
  assert.deepEqual(names(""), [["In this project", "lamp"], ["Yours, for all projects", "parts", "old"], ["KiCad's", "Device"]]);
  assert.deepEqual(names("more res"), [["KiCad's", "Device"]]);
  assert.deepEqual(names("problem"), [["Yours, for all projects", "old"]]);
});

test("a library is called like its file", () => {
  assert.deepEqual(["/a/b.parts.kicad_sym", "C:\\x\\R.pretty\\", "/a/set.kicad_symdir"].map(nameOf), ["b.parts", "R", "set"]);
});
