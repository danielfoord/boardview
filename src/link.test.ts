import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { test } from "node:test";
import { chosen } from "./link.ts";
import { openProject } from "./project.ts";

const project = await openProject(fileURLToPath(new URL("../examples/night-light/night-light.kicad_pro", import.meta.url)), (path) => readFile(path));

test("a link selects its parts and its net", () => {
  assert.deepEqual(chosen({ parts: ["Q1"], net: null }, project), { selection: [{ type: "ref", key: "Q1" }], missing: "" });
  assert.deepEqual(chosen({ parts: ["Q1", "R1", "Q1"], net: "GND" }, project).selection, [
    { type: "ref", key: "Q1" }, { type: "ref", key: "R1" }, { type: "net", key: "GND" },
  ]);
  assert.deepEqual(chosen({ parts: [], net: "/Left/GATE" }, project).selection, [{ type: "net", key: "/Left/GATE" }]);
  assert.deepEqual(chosen({ parts: [], net: null }, project), { selection: [], missing: "" });
});

test("what isn't there is named, and the rest is selected", () => {
  const { selection, missing } = chosen({ parts: ["R99", "R1"], net: "+9V" }, project);
  assert.deepEqual(selection, [{ type: "ref", key: "R1" }]);
  assert.equal(missing, "R99, net +9V are not on the board or in the schematic of night-light.");
  assert.equal(chosen({ parts: ["u1"], net: null }, project).missing, "u1 is not on the board or in the schematic of night-light.");
});

test("a plus that a link lost is found again", () => {
  const board = { ...project.board!, nets: ["+5V"] };
  assert.deepEqual(chosen({ parts: [], net: " 5V" }, { ...project, board }).selection, [{ type: "net", key: "+5V" }]);
});

test("a board without its project's file is shown all the same", async () => {
  const alone = await openProject("/a/night-light.kicad_pro", (path) => {
    if (!path.endsWith(".kicad_pcb")) throw new Error("No such file or directory");
    return readFile(new URL("../examples/night-light/night-light.kicad_pcb", import.meta.url));
  });
  assert.deepEqual([alone.board?.parts.length, alone.problems], [9, []]);
});
