import assert from "node:assert/strict";
import { test } from "node:test";
import { hintsOf } from "./names.ts";

test("a name that is there once needs no folder", () => {
  assert.deepEqual(hintsOf([]), []);
  assert.deepEqual(hintsOf(["/a/lamp.kicad_pro", "/a/clock.kicad_pro"]), ["", ""]);
});

test("projects of the same name are told apart by their folders, as few as it takes", () => {
  assert.deepEqual(hintsOf(["/lamp/main.kicad_pro", "/clock/main.kicad_pro", "/clock/power.kicad_pro"]), ["lamp", "clock", ""]);
  // Both are in a folder "board".
  assert.deepEqual(hintsOf(["/x/lamp/board/main.kicad_pro", "/x/clock/board/main.kicad_pro"]), ["lamp/board", "clock/board"]);
  // Only as far as each needs.
  assert.deepEqual(hintsOf(["/a/one/main.kicad_pro", "/b/one/main.kicad_pro", "/b/two/main.kicad_pro"]), ["a/one", "b/one", "two"]);
  assert.deepEqual(hintsOf(["C:\\lamp\\main.kicad_pro", "C:\\clock\\main.kicad_pro"]), ["lamp", "clock"]);
});

test("a file whose whole path ends another's is named with all of it", () => {
  assert.deepEqual(hintsOf(["/b/main.kicad_pro", "/a/b/main.kicad_pro"]), ["/b", "a/b"]);
});
