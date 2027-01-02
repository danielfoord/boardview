// What the user reads before a net gets another name.
import assert from "node:assert/strict";
import { test } from "node:test";
import type { Named } from "./labels.ts";
import { namesOf, type Preview, told, whereOf } from "./renaming.ts";
import type { Doc, Piece } from "./types.ts";

const named = (kind: Named["kind"], text: string, place: string, net = `/${text}`): Named => ({ kind, text, net, file: "", place, sheet: "", id: "", at: [0, 0], part: null });
const titles: Record<string, string> = { "/r": "lamp", "/r/a": "Left", "/r/b": "Right" };
const preview = (more: Partial<Preview>): Preview => ({ was: "/EN", now: "/ON", changes: [named("label", "EN", "/r")], stay: [], nets: [["/EN", "/ON"]], on_board: 0, rules: [], in_rules: false, is_bus: false, ...more });
const says = (p: Preview, typed = "ON") => told(p, typed, (place) => titles[place]!).map((t) => [t.title, ...t.lines]);

test("each sheet says what is on it", () => {
  const changes = [named("label", "EN", "/r"), named("sheet-pin", "EN", "/r"), named("sheet-pin", "EN", "/r"), named("above", "EN", "/r/a"), named("power", "EN", "/r/b")];
  assert.deepEqual(says(preview({ changes })), [["On the sheets", "lamp: 1 label, 2 pins of sheets", "Left: 1 label for the sheet above", "Right: 1 supply"]]);
});

test("the board and the net classes are listed too", () => {
  const rules = [{ pattern: "/EN", class: "Power", now: "/ON" }, { pattern: "/E*", class: "Wide", now: null }];
  const [, board, classes, mind] = says(preview({ on_board: 12, rules, in_rules: true }));
  assert.deepEqual([board, classes], [["On the board", "12 pads, tracks and zones"], ["In the net classes", "/EN becomes /ON, in Power"]]);
  assert.deepEqual(mind, ["Worth knowing", "/E* no longer puts it into Wide.", "The project's own design rules name it. They stay as they are."]);
});

test("other nets that change with it are named, with slashes as the user writes them", () => {
  const [, mind] = says(preview({ nets: [["/EN", "/ON"], ["/b/A{slash}B", "/b/ON"]] }));
  assert.deepEqual(mind, ["Worth knowing", "/b/A/B becomes /b/ON: the same file is used there."]);
});

test("a net that has another name as well can be called after that", () => {
  const stay = [named("label", "B", "/r"), named("label", "B", "/r")];
  assert.deepEqual(says(preview({ now: "/B", nets: [["/EN", "/B"]], stay })).slice(1), [["Worth knowing", "The net is then called /B, after another name that it has."], ["Other names of this net, which stay", "lamp: B"]]);
  assert.match(says(preview({ was: "/B", now: "/B", nets: [], stay }))[1]![1]!, /^The net is still called/);
  assert.equal(says(preview({ stay })).length, 2, "it is called as the user wants");
});

test("the same name changes nothing", () => {
  assert.deepEqual(says(preview({ now: "/EN", nets: [] }), " EN "), []);
  assert.deepEqual(says(preview({ changes: [] })), []);
});

test("the name that the net is called after comes first of those that can change", () => {
  const said = [named("sheet-pin", "IN", "/r", "/Left/IN"), named("label", "A{slash}B", "/r"), named("label", "IN", "/r/a", "/Left/IN")];
  const about = { name: "/A{slash}B", net: "/A{slash}B", said, buses: [], members: [], pins: 2, is_bus: false };
  assert.deepEqual(namesOf(about), ["A/B", "IN"]);
  // All nets in a bus change with its name, so that it comes last.
  const buses = [named("label", "A{slash}B[0..1]", "/r"), named("sheet-pin", "X[0..1]", "/r")];
  assert.deepEqual(namesOf({ ...about, buses, members: ["X0"] }), ["A/B", "IN", "X0", "A/B[0..1]", "X[0..1]"]);
  assert.deepEqual(namesOf({ ...about, name: "X[0..1]", said: [], buses, members: ["X0", "X1"], is_bus: true }), ["A/B[0..1]", "X[0..1]"]);
});

test("another name for a bus lists all nets in it", () => {
  const nets: Preview["nets"] = [["/D0", "/E0"], ["/D1", "/E1"]], changes = [named("label", "D[0..1]", "/r"), named("label", "D0", "/r")];
  assert.deepEqual(says(preview({ was: "/D0", now: "/E0", nets, changes, is_bus: true }), "E[0..1]"), [["On the sheets", "lamp: 2 labels"], ["Nets", "/D0 becomes /E0", "/D1 becomes /E1"]]);
});

test("the net of what is selected is known by a wire, a label or a supply", () => {
  const piece = (id: string, kind: string, net?: string, ref?: string): Piece => ({ id, kind, locked: false, items: [{ layer: "", x: 0, y: 0, net }], ref });
  const all = [piece("part", "symbol", "A", "U1"), piece("block", "sheet", "A"), piece("text", "text"), piece("wire", "wire", "A"), piece("supply", "symbol", "GND")];
  const doc = { path: "/r", pieces: new Map(all.map((p) => [p.id, p])) } as unknown as Doc, item = (key: string) => ({ type: "item", key }) as const;
  assert.deepEqual(whereOf(doc, [item("text"), item("block"), item("supply")]), { sheet: "/r", id: "supply", name: null });
  assert.deepEqual(whereOf(doc, [{ type: "net", key: "A" }]), { sheet: "/r", id: "wire", name: "A" });
  assert.deepEqual(whereOf(doc, [{ type: "net", key: "B" }]), { sheet: "", id: "", name: "B" }, "it isn't on this sheet");
  assert.deepEqual(whereOf(null, [{ type: "net", key: "A" }]), { sheet: "", id: "", name: "A" });
  assert.deepEqual([whereOf(doc, [{ type: "ref", key: "U1", id: "part" }]), whereOf(doc, [])], [null, null]);
});
