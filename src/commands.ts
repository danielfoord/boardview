// What can be done, where it is in the menu, and the shortcuts for it: BoardView's own, or those that KiCad has.
// Shortcuts are written as "Shift+Mod+F", where Mod is ⌘ on macOS and Ctrl elsewhere. "D@board" only counts on a board.
import type { Kind } from "./grid.ts";

export interface Command {
  id: string;
  name: string;
  menu: "BoardView" | "File" | "Edit" | "Place" | "Sheet" | "View";
  /** The drawings that it is for, if not for both. */
  on?: Kind;
  /** BoardView's own shortcuts. */
  own: string[];
  /** KiCad's, where they are others. */
  kicad?: string[];
  /** Other words for it, such as KiCad's, to find it by. */
  also?: string;
}

const command = (menu: Command["menu"]) => (id: string, name: string, own: string[] = [], more: Partial<Command> = {}): Command => ({ id, name, menu, own, ...more });
const [app, file, edit, place, sheet, view] = [command("BoardView"), command("File"), command("Edit"), command("Place"), command("Sheet"), command("View")];

/** In the order of the menu. */
export const COMMANDS: readonly Command[] = [
  app("updates", "Check for Updates…"),
  app("shortcuts", "Commands and Shortcuts…", ["Shift+Mod+P"], { kicad: ["Mod+F1", "Shift+Mod+P"], also: "list hotkeys keyboard preferences settings" }),
  file("new-project", "New Project…", ["Mod+N"]),
  file("open", "Open Folder…", ["Mod+O"]),
  file("reload", "Reload", ["Mod+R"], { kicad: ["F5", "Mod+R"], also: "refresh" }),
  file("save", "Save", ["Mod+S"]),
  file("page", "Page and Title…", [], { also: "page settings paper size title block drawing sheet border" }),
  file("libraries", "Libraries…", [], { also: "manage symbol footprint library tables" }),
  file("close-tab", "Close Tab", ["Mod+W"]),
  file("next-tab", "Next Tab", ["Ctrl+Tab", "Shift+Mod+]"]),
  file("previous-tab", "Previous Tab", ["Ctrl+Shift+Tab", "Shift+Mod+["]),
  edit("undo", "Undo", ["Mod+Z"]),
  edit("redo", "Redo", ["Shift+Mod+Z", "Mod+Y"]),
  edit("duplicate", "Duplicate", ["Mod+D"]),
  edit("array", "Duplicate as Array…", [], { kicad: ["Mod+T"], also: "create array" }),
  edit("select-all", "Select All", ["Mod+A"]),
  edit("select-none", "Select Nothing", [], { kicad: ["Shift+Mod+A"], also: "unselect all deselect" }),
  edit("select-joined", "Select Connected", ["Shift+Mod+A"], { kicad: ["U@board"], also: "expand connection" }),
  edit("box", "Select in a Box", ["B"], { kicad: [] }),
  edit("move", "Move", ["M"]),
  edit("drag", "Move with Wires", ["G"], { kicad: ["G", "D@board"], also: "drag" }),
  edit("turn", "Turn Left", ["R"], { also: "rotate counterclockwise" }),
  edit("turn-back", "Turn Right", ["Shift+R"], { also: "rotate clockwise" }),
  edit("flip-over", "Flip to the Other Side", ["F"], { on: "board", also: "change side" }),
  edit("mirror-across", "Mirror Left to Right", ["X"], { on: "schematic", also: "mirror horizontally" }),
  edit("mirror-down", "Mirror Top to Bottom", ["Y"], { on: "schematic", also: "mirror vertically" }),
  edit("edit-value", "Change the Value", ["V"], { kicad: ["V@schematic"], also: "edit value" }),
  edit("edit-reference", "Change the Reference", [], { kicad: ["U@schematic"], also: "edit reference designator" }),
  edit("edit-footprint", "Change the Footprint", [], { on: "schematic", kicad: ["F"], also: "edit footprint" }),
  edit("edit-part", "Edit the Symbol or Footprint…", ["Mod+E"], { also: "symbol editor footprint editor library" }),
  edit("rename-net", "Rename the Net…", [], { also: "change label name everywhere power supply" }),
  edit("bus-groups", "Names for Groups of Nets…", [], { also: "bus alias definitions vector members" }),
  edit("swap", "Swap for Another…", [], { also: "change symbol footprint replace exchange" }),
  edit("renew", "Update from Libraries…", [], { also: "update symbols footprints from library" }),
  edit("delete", "Delete", ["Delete", "Backspace"], { also: "remove" }),
  edit("find", "Find…", ["Mod+F"], { also: "search" }),
  place("place", "Part…", ["A"], { also: "add symbol footprint library" }),
  place("place-power", "Power Symbol…", ["P"], { on: "schematic", also: "add power port supply net ground gnd vcc" }),
  place("wire", "Wires", ["W"], { on: "schematic", also: "draw line connect" }),
  place("bus", "Buses", ["Shift+W"], { on: "schematic", kicad: ["B"], also: "draw line connect" }),
  place("wire-side", "Corner of the Wire on the Other Side", ["/"], { on: "schematic", also: "switch segment posture" }),
  place("wire-bend", "Wires Square, Slanted or at Any Angle", ["Shift+Space"], { on: "schematic", also: "line mode 90 45 degrees free" }),
  place("label", "Label…", ["L"], { on: "schematic", also: "add local net name" }),
  place("label-all", "Label for the Whole Project…", ["Shift+L"], { on: "schematic", kicad: ["Mod+L"], also: "add global net name" }),
  place("label-above", "Label for the Sheet Above…", ["H"], { on: "schematic", also: "add hierarchical sheet pin port" }),
  place("label-class", "Net Class Label…", [], { on: "schematic", also: "add directive flag rule" }),
  place("bus-out", "Take Nets out of a Bus…", ["C"], { on: "schematic", also: "unfold break out members entries" }),
  place("bus-entry", "Bus Entries", ["Z"], { on: "schematic", also: "wire to bus" }),
  place("no-connect", "No-Connect Marks", ["Q"], { on: "schematic", also: "flag unconnected open pin" }),
  place("no-connect-unused", "No-Connect Marks on All Unused Pins", [], { on: "schematic", also: "flag unconnected open part" }),
  sheet("sheet-new", "New Sheet", [], { also: "add top-level hierarchical page" }),
  sheet("sheet-add", "Add a Sheet from a File…", [], { also: "import existing" }),
  sheet("sheet-rename", "Rename the Sheet"),
  sheet("sheet-up", "Move the Sheet Up", [], { also: "order page number" }),
  sheet("sheet-down", "Move the Sheet Down", [], { also: "order page number" }),
  sheet("sheet-remove", "Remove the Sheet…", [], { also: "delete" }),
  view("show-board", "Board", ["Mod+1"], { also: "pcb" }),
  view("show-schematic", "Schematic", ["Mod+2"]),
  view("show-both", "Board and Schematic", ["Mod+3"]),
  view("show-parts", "Parts", ["Mod+4"], { also: "symbol fields table" }),
  view("zoom-in", "Zoom In", ["Mod+=", "Mod++"], { kicad: ["F1", "Mod+=", "Mod++"] }),
  view("zoom-out", "Zoom Out", ["Mod+-"], { kicad: ["F2", "Mod+-"] }),
  view("fit", "Fit", ["Mod+0"], { kicad: ["Home", "Mod+0"], also: "zoom to fit" }),
  view("flip", "Other Side of the Board", ["Shift+Mod+F"], { also: "flip board view" }),
  view("measure", "Measure", ["Shift+Mod+M"], { also: "ruler" }),
  view("unit", "Millimetres, Mils or Inches", ["Mod+U"], { also: "switch units" }),
  view("grid", "Show or Hide the Grid"),
  view("grid-finer", "Finer Grid", ["N"], { also: "switch to next grid" }),
  view("grid-coarser", "Coarser Grid", ["Shift+N"], { also: "switch to previous grid" }),
  view("theme-system", "Theme: System"),
  view("theme-light", "Theme: Light"),
  view("theme-dark", "Theme: Dark"),
];

/** Those that always do the same. */
export const FIXED: readonly { name: string; keys: string[] }[] = [
  { name: "Cut", keys: ["Mod+X"] },
  { name: "Copy", keys: ["Mod+C"] },
  { name: "Paste", keys: ["Mod+V"] },
  { name: "Go back one step", keys: ["Escape"] },
  { name: "Click at the crosshair, or put down what is held", keys: ["Enter"] },
  { name: "Move what is selected or held, or else the crosshair", keys: ["←", "→", "↑", "↓"] },
  { name: "The same by ten steps", keys: ["Shift+←", "Shift+→", "Shift+↑", "Shift+↓"] },
  { name: "Move the drawing with the pointer, while it is held down", keys: ["Space"] },
];
const TAKEN = new Set(["Mod+X", "Mod+C", "Mod+V", "Escape", "Enter", "Shift+Enter", "Space", "Tab", "Shift+Tab", "Mod+Q", "Shift+Mod+W", "Mod+H", "Alt+Mod+H", "Mod+M", "Ctrl+Mod+F", ...["Left", "Right", "Up", "Down"].flatMap((a) => [`Arrow${a}`, `Shift+Arrow${a}`])]);

export type SetName = "own" | "kicad";
/** The set that was chosen, and the commands that were given others since. */
export interface Choice {
  set: SetName;
  changed: Record<string, string[]>;
}

export const keysOf = (c: Command, { set, changed }: Choice): string[] => changed[c.id] ?? standard(c, set);
export const standard = (c: Command, set: SetName): string[] => (set === "kicad" && c.kicad) || c.own;

const ORDER = ["Ctrl", "Alt", "Shift", "Mod"];
/** The same way for each: the place is left out, and only macOS has a Ctrl of its own. */
export function plain(keys: string, mac: boolean): string {
  const all = keys.split("@")[0]!.split(/\+(?=.)/).map((k) => (k === "Ctrl" && !mac ? "Mod" : k)), last = all.pop()!;
  return [...ORDER.filter((m) => all.includes(m)), last].join("+");
}
const placeOf = (keys: string, c: Command): Kind | undefined => (keys.split("@")[1] as Kind | undefined) ?? c.on;
const meet = (a: Kind | undefined, b: Kind | undefined) => !a || !b || a === b;

/** What was pressed. Null for a key that only changes others. */
export function pressed(e: Pick<KeyboardEvent, "key" | "code" | "shiftKey" | "metaKey" | "ctrlKey" | "altKey">, mac: boolean): string | null {
  if (/^(Shift|Control|Alt|AltGraph|Meta|CapsLock|Fn|Dead|Process|Unidentified)$/.test(e.key)) return null;
  const mod = mac ? e.metaKey : e.ctrlKey;
  let { key } = e, shift = e.shiftKey;
  // With ⌥ a letter is another one, and brackets need it on some keyboards.
  if (e.altKey && /^(Key|Digit)/.test(e.code)) key = e.code.slice(-1);
  else if (mod && /^Bracket/.test(e.code)) key = e.code === "BracketLeft" ? "[" : "]";
  // What Shift makes of it is in the sign already.
  else if (key.length === 1 && key !== " " && key.toLowerCase() === key.toUpperCase()) shift = false;
  const name = key === " " ? "Space" : key.length === 1 ? key.toUpperCase() : key;
  return [...(mac && e.ctrlKey ? ["Ctrl"] : []), ...(e.altKey ? ["Alt"] : []), ...(shift ? ["Shift"] : []), ...(mod ? ["Mod"] : []), name].join("+");
}

/** The command for what was pressed in a drawing. One whose shortcut was changed comes before the others. */
export function commandFor(keys: string, on: Kind, choice: Choice, mac: boolean): Command | undefined {
  const all = COMMANDS.filter((c) => keysOf(c, choice).some((k) => plain(k, mac) === keys && meet(placeOf(k, c), on)));
  return all.find((c) => choice.changed[c.id]) ?? all[0];
}

/** Why it can't be one. */
export function refusal(keys: string, mac: boolean): string | undefined {
  if (!TAKEN.has(keys)) return;
  const fixed = FIXED.find((f) => f.keys.includes(keys));
  return `${shown(keys, mac)} always does the same${fixed ? `: ${fixed.name.charAt(0).toLowerCase()}${fixed.name.slice(1)}` : ""}.`;
}

/** Other commands with this shortcut, where both count. */
export const clashing = (keys: string, c: Command, choice: Choice, mac: boolean): Command[] =>
  COMMANDS.filter((other) => other !== c && keysOf(other, choice).some((k) => plain(k, mac) === plain(keys, mac) && meet(placeOf(k, other), placeOf(keys, c))));

/** With the shortcuts for a command that its set has. */
export function reset(choice: Choice, c: Command): Choice {
  const { [c.id]: _, ...rest } = choice.changed;
  return { ...choice, changed: rest };
}
/** With other shortcuts for a command. Those of its set are no change. */
export function changedTo(choice: Choice, c: Command, keys: string[]): Choice {
  const before = reset(choice, c);
  return keys.join() === standard(c, choice.set).join() ? before : { ...before, changed: { ...before.changed, [c.id]: keys } };
}
/** Gives a command a shortcut, in the place of one that it has or beside it, and takes it from those that had it. */
export function given(choice: Choice, c: Command, keys: string, before: string | null, mac: boolean): Choice {
  let next = choice;
  for (const other of clashing(keys, c, choice, mac)) next = changedTo(next, other, keysOf(other, choice).filter((k) => plain(k, mac) !== plain(keys, mac)));
  const now = keysOf(c, choice).filter((k) => plain(k, mac) !== keys || k === before);
  return changedTo(next, c, before !== null && now.includes(before) ? now.map((k) => (k === before ? keys : k)) : [...now, keys]);
}

const SIGNS: Record<string, string> = { Ctrl: "⌃", Alt: "⌥", Shift: "⇧", Mod: "⌘", Backspace: "⌫", Delete: "⌦", Escape: "Esc", Enter: "↩", Tab: "⇥" };
const WORDS: Record<string, string> = { Mod: "Ctrl", Escape: "Esc", Delete: "Del" };
/** As it is written on this system: ⇧⌘F or Ctrl+Shift+F. */
export function shown(keys: string, mac: boolean): string {
  const all = plain(keys, mac).split(/\+(?=.)/);
  if (mac) return all.map((k) => SIGNS[k] ?? k).join("");
  return [...["Mod", "Alt", "Shift"].filter((m) => all.slice(0, -1).includes(m)), all.at(-1)!].map((k) => WORDS[k] ?? k).join("+");
}
/** With the drawing that it is for, if it is only for one. */
export function shownAt(keys: string, c: Command, mac: boolean): string {
  const on = placeOf(keys, c);
  return shown(keys, mac) + (on ? ` on a ${on === "board" ? "board" : "sheet"}` : "");
}

/** For the menu on macOS: the first with ⌘ or ⌃ that counts everywhere. Others it would take from text fields. */
export const forMenu = (c: Command, choice: Choice): string | null => keysOf(c, choice).find((k) => !k.includes("@") && /\b(Mod|Ctrl)\+/.test(k)) ?? null;
/** As Tauri writes it. */
export const accelerator = (keys: string): string => keys.replace("Ctrl", "Control").replace("Mod", "CmdOrCtrl");

/** Those with all of these words in what is said about them. */
export function matching(words: string, choice: Choice, mac: boolean): Command[] {
  const all = words.toLowerCase().split(/\s+/).filter(Boolean);
  return COMMANDS.filter((c) => {
    const text = [c.menu, c.name, c.also ?? "", ...keysOf(c, choice).flatMap((k) => [shown(k, mac), plain(k, mac)])].join(" ").toLowerCase();
    return all.every((w) => text.includes(w));
  });
}
