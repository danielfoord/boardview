import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";
import { accelerator, changedTo, type Choice, clashing, type Command, commandFor, COMMANDS, forMenu, given, keysOf, matching, pressed, refusal, shown, shownAt } from "./commands.ts";

const own: Choice = { set: "own", changed: {} }, kicad: Choice = { set: "kicad", changed: {} };
const of = (id: string) => COMMANDS.find((c) => c.id === id)!;
const key = (key: string, more: Partial<KeyboardEvent> = {}) => ({ key, code: /^[a-z]$/i.test(key) ? `Key${key.toUpperCase()}` : "", shiftKey: false, metaKey: false, ctrlKey: false, altKey: false, ...more });

test("the sets have no shortcut for two commands, and none that is always the same", () => {
  for (const choice of [own, kicad])
    for (const mac of [true, false])
      for (const c of COMMANDS)
        for (const k of keysOf(c, choice)) {
          assert.deepEqual(clashing(k, c, choice, mac).map((o) => o.id), [], `${choice.set}: ${k} of ${c.id}`);
          assert.equal(refusal(k, mac), undefined, k);
        }
});

test("who knows KiCad's keys can move, turn and delete", () => {
  const does = (k: string, on: "board" | "schematic") => commandFor(k, on, kicad, true)?.id;
  assert.deepEqual(["M", "R", "Shift+R", "G", "Delete", "Backspace"].map((k) => does(k, "board")), ["move", "turn", "turn-back", "drag", "delete", "delete"]);
  // The same key can be for something else in each of KiCad's editors.
  assert.deepEqual(["F", "U", "D", "X", "V"].map((k) => does(k, "board")), ["flip-over", "select-joined", "drag", undefined, undefined]);
  assert.deepEqual(["F", "U", "D", "X", "V"].map((k) => does(k, "schematic")), ["edit-footprint", "edit-reference", undefined, "mirror-across", "edit-value"]);
  assert.deepEqual(["Home", "F1", "F2", "F5", "Mod+Y", "Mod+T", "N"].map((k) => does(k, "board")), ["fit", "zoom-in", "zoom-out", "reload", "redo", "array", "grid-finer"]);
});

test("wires have the keys that KiCad has for them, on a sheet only", () => {
  for (const choice of [own, kicad]) {
    const does = (k: string, on: "board" | "schematic") => commandFor(k, on, choice, false)?.id;
    assert.deepEqual(["W", "/", "Shift+Space", "Q"].map((k) => does(k, "schematic")), ["wire", "wire-side", "wire-bend", "no-connect"]);
    assert.deepEqual(["W", "/", "Shift+Space", "Q"].map((k) => does(k, "board")), [undefined, undefined, undefined, undefined]);
  }
  assert.equal(pressed(key(" ", { shiftKey: true }), true), "Shift+Space");
});

test("what is pressed is the same on every keyboard", () => {
  const all: [Partial<KeyboardEvent> & { key: string }, string, string][] = [
    [{ key: "r" }, "R", "R"],
    [{ key: "R", shiftKey: true }, "Shift+R", "Shift+R"],
    [{ key: "s", metaKey: true }, "Mod+S", "S"],
    [{ key: "s", ctrlKey: true }, "Ctrl+S", "Mod+S"],
    // Shift is in the sign, and with ⌥ the letter would be another one.
    [{ key: "+", shiftKey: true, metaKey: true, ctrlKey: true }, "Ctrl+Mod++", "Mod++"],
    [{ key: "ƒ", code: "KeyF", altKey: true }, "Alt+F", "Alt+F"],
    [{ key: "}", code: "BracketRight", shiftKey: true, metaKey: true, ctrlKey: true }, "Ctrl+Shift+Mod+]", "Shift+Mod+]"],
    [{ key: " " }, "Space", "Space"],
    [{ key: "F5" }, "F5", "F5"],
  ];
  for (const [e, mac, other] of all) assert.deepEqual([pressed(key(e.key, e), true), pressed(key(e.key, e), false)], [mac, other], e.key);
  assert.equal(pressed(key("Shift", { shiftKey: true }), true), null);
  // Ctrl and Mod are one where there is no ⌘.
  assert.equal(commandFor(pressed(key("Tab", { ctrlKey: true }), false)!, "board", own, false)?.id, "next-tab");
  assert.equal(commandFor(pressed(key("Tab", { ctrlKey: true }), true)!, "board", own, true)?.id, "next-tab");
});

test("a shortcut that is given to a command is taken from the one that had it", () => {
  const next = given(own, of("array"), "Mod+D", null, true);
  assert.deepEqual(next.changed, { array: ["Mod+D"], duplicate: [] });
  assert.equal(commandFor("Mod+D", "board", next, true)?.id, "array");
  // In the place of another, and back to what the set has.
  const moved = given(own, of("move"), "Shift+M", "M", true);
  assert.deepEqual([moved.changed, given(moved, of("move"), "M", "Shift+M", true)], [{ move: ["Shift+M"] }, own]);
  // Only where both count.
  assert.deepEqual(given(kicad, of("edit-footprint"), "M", "F", true).changed, { "edit-footprint": ["M"], move: [] });
  assert.deepEqual(given(own, of("mirror-across"), "F", "X", true).changed, { "mirror-across": ["F"] });
  // With another set a change can clash. What was changed wins, and both say so.
  const other: Choice = { set: "kicad", changed: { unit: ["Mod+T"] } };
  assert.deepEqual([clashing("Mod+T", of("unit"), other, true).map((c) => c.id), commandFor("Mod+T", "board", other, true)?.id], [["array"], "unit"]);
  assert.deepEqual(changedTo(other, of("unit"), ["Mod+U"]), kicad);
});

test("a shortcut is written as the system does, and found by it", () => {
  assert.deepEqual(["Shift+Mod+F", "Ctrl+Tab", "Delete", "Mod+-", "Mod++", "D@board"].map((k) => [shownAt(k, of("drag"), true), shown(k, false)]), [["⇧⌘F", "Ctrl+Shift+F"], ["⌃⇥", "Ctrl+Tab"], ["⌦", "Del"], ["⌘-", "Ctrl+-"], ["⌘+", "Ctrl++"], ["D on a board", "D"]]);
  // F is for both.
  assert.deepEqual([shownAt("F", of("flip-over"), true), shownAt("F", of("edit-footprint"), true)], ["F on a board", "F on a sheet"]);
  const ids = (words: string) => matching(words, kicad, true).map((c) => c.id);
  assert.deepEqual([ids("rotate"), ids("⌘t"), ids("edit zzz")], [["turn", "turn-back"], ["array"], []]);
  assert.match(refusal("Escape", true)!, /Esc always does the same: go back one step/);
});

test("the menu on macOS has every command, with BoardView's own shortcuts until the page says others", async () => {
  const text = await readFile(new URL("../src-tauri/src/menu.rs", import.meta.url), "utf8");
  const items = new Map([...text.matchAll(/item\("([\w-]+)", "([^"]+)", (?:None|Some\("([^"]+)"\))\)/g)].map(([, id, name, keys]) => [id!, { name: name!, keys }]));
  const themes = COMMANDS.filter((c) => c.id.startsWith("theme-"));
  for (const c of COMMANDS as readonly Command[]) {
    if (themes.includes(c)) continue;
    const keys = forMenu(c, own);
    assert.deepEqual(items.get(c.id), { name: c.name, keys: keys ? accelerator(keys) : undefined }, c.id);
  }
  assert.equal(items.size, COMMANDS.length - themes.length);
  assert.deepEqual([accelerator("Shift+Mod+F"), accelerator("Ctrl+Shift+Tab")], ["Shift+CmdOrCtrl+F", "Control+Shift+Tab"]);
  // Plain letters are for the page: a menu would take them from a text field.
  assert.equal(forMenu(of("move"), own), null);
  assert.equal(forMenu(of("fit"), kicad), "Mod+0");
});

test("every command does something, and every button that says a shortcut has one of them", async () => {
  const text = await readFile(new URL("./ui/commands.ts", import.meta.url), "utf8"), page = await readFile(new URL("../index.html", import.meta.url), "utf8");
  const does = [...text.split("const commands: Record")[1]!.split("\n};")[0]!.matchAll(/^ {2}"?([\w-]+)"?(?::|,|\()/gm)].map(([, id]) => id!);
  assert.deepEqual(does.sort(), COMMANDS.map((c) => c.id).sort());
  for (const [, id] of page.matchAll(/data-keys="([^"]+)"/g)) assert.ok(of(id!), id);
});
