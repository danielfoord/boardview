// The menu, the buttons and the keyboard.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Pane } from "../pane.ts";
import { themeButton } from "../theme.ts";
import type { Point } from "../types.ts";
import { offerUpdates } from "../updates.ts";
import { dialogOpen } from "./ask.ts";
import { clickThere, pointerThere, step, there } from "./crosshair.ts";
import { $, log, mac } from "./dom.ts";
import { redo, save, undo } from "./edit.ts";
import { field } from "./finder.ts";
import { choose, openFolder } from "./folder.ts";
import { look, showLayers } from "./layers.ts";
import { showKinds } from "./kinds.ts";
import { current, flip, showLayout } from "./layout.ts";
import { load } from "./load.ts";
import { flipOver, holds, letGo, mirror, nudge, putHere, remove, take, turn } from "./mover.ts";
import { notice } from "./notice.ts";
import { selectAll, selectJoined, startBox } from "./pointer.ts";
import { drawDetail } from "./selection.ts";
import { type Layout, page, panes, shown, tabs } from "./shown.ts";
import { duplicate, duplicateAsArray } from "./clipboard.ts";
import { showStatus } from "./status.ts";
import { selectRows } from "./table.ts";
import { closeTab, cycle } from "./tabs.ts";
import { back, resize, switchGrid, switchUnit, toggle, use } from "./tools.ts";
import "./versions.ts";

const setTheme = themeButton($("#theme"), () => {
  page.theme = document.documentElement.dataset.theme === "light" ? "light" : "dark";
  showLayers();
  look();
});
const checkForUpdates = offerUpdates("BoardView", $(".finder"), "Installing closes every tab but the one in front.");

/** In a text field, undoing is about what was typed there. */
const typing = () => document.activeElement?.matches("input:not([type=checkbox]), select") ?? false;
const inField = (command: "undo" | "redo", other: () => void) => () => {
  if (typing()) document.execCommand(command);
  else if (page.canEdit && !dialogOpen()) other();
};
function setEditing(can: boolean): void {
  page.canEdit = can;
  showStatus();
  showKinds();
  look();
  drawDetail();
}
void invoke<boolean>("only_look").then((only) => setEditing(!only));
$("#editing").addEventListener("click", async () => {
  const onlyLook = page.canEdit;
  try {
    await invoke("set_only_look", { onlyLook });
  } catch (e) {
    return notice(String(e));
  }
  setEditing(!onlyLook);
  log(onlyLook ? "only looks" : "can edit");
  // Rust takes in the files while they are read.
  for (const tab of tabs) void load(tab);
});

/** For what is selected in a drawing, if that can be changed now. */
const edits = (what: () => void) => () => void (page.canEdit && shown.layout !== "parts" && !typing() && !dialogOpen() && what());
const pickUp = (wires: boolean) =>
  edits(() => {
    if (holds()) return;
    use("select");
    take(wires, (pane) => pointerThere(pane) ?? pane.over);
  });

const commands: Record<string, () => void> = {
  updates: () => void checkForUpdates(),
  open: () => void choose(),
  reload: () => shown.folder && void openFolder(shown.folder.path),
  "close-tab": () => void (dialogOpen() || closeTab(shown)),
  save: () => void (page.canEdit && !dialogOpen() && save()),
  undo: inField("undo", () => void (letGo() || undo())),
  redo: inField("redo", redo),
  "select-all": () => (typing() ? void document.execCommand("selectAll") : dialogOpen() || (shown.layout === "parts" ? selectRows() : selectAll())),
  "select-joined": () => dialogOpen() || shown.layout === "parts" || selectJoined(),
  move: pickUp(false),
  drag: pickUp(true),
  turn: edits(() => turn(90)),
  "turn-back": edits(() => turn(-90)),
  "flip-over": edits(flipOver),
  "mirror-across": edits(() => mirror(false)),
  "mirror-down": edits(() => mirror(true)),
  delete: edits(() => void remove()),
  duplicate: edits(() => void duplicate()),
  array: edits(() => void duplicateAsArray()),
  find: () => field.focus(),
  "show-board": () => showLayout("board"),
  "show-schematic": () => showLayout("schematic"),
  "show-both": () => showLayout("both"),
  "show-parts": () => showLayout("parts"),
  "zoom-in": () => current().zoom(1.4),
  "zoom-out": () => current().zoom(1 / 1.4),
  fit: () => Object.values(panes).forEach((p) => p.fit()),
  flip: () => flip(!shown.flipped),
  grid: switchGrid,
  "grid-finer": () => resize(1),
  "grid-coarser": () => resize(-1),
  unit: switchUnit,
  measure: () => dialogOpen() || shown.layout === "parts" || toggle("measure"),
  "theme-system": () => setTheme("system"),
  "theme-light": () => setTheme("light"),
  "theme-dark": () => setTheme("dark"),
};
void listen<string>("menu", ({ payload }) => commands[payload]?.());
$("#open").addEventListener("click", () => commands.open!());
$("#empty .primary").addEventListener("click", () => commands.open!());
$("#tab-add").addEventListener("click", () => commands.open!());
$("#fit").addEventListener("click", () => commands.fit!());
$("#save").addEventListener("click", () => commands.save!());
$("#measure").addEventListener("click", () => commands.measure!());
$("#unit").addEventListener("click", () => commands.unit!());
$("#undo").addEventListener("click", () => commands.undo!());
$("#redo").addEventListener("click", redo);
for (const b of document.querySelectorAll<HTMLElement>("[data-layout]")) b.addEventListener("click", () => showLayout(b.dataset.layout as Layout));
for (const b of document.querySelectorAll<HTMLElement>("[data-side]")) b.addEventListener("click", () => flip(b.dataset.side === "back"));

// On macOS the menu has these.
const KEYS: Record<string, string> = { o: "open", r: "reload", w: "close-tab", s: "save", z: "undo", y: "redo", a: "select-all", f: "find", 1: "show-board", 2: "show-schematic", 3: "show-both", 4: "show-parts", u: "unit", d: "duplicate", "=": "zoom-in", "+": "zoom-in", "-": "zoom-out", 0: "fit" };
$("#updates").hidden = mac;
$("#updates").addEventListener("click", () => commands.updates!());

const ARROWS: Record<string, Point> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
const PLAIN: Record<string, string> = { m: "move", g: "drag", r: "turn", R: "turn-back", f: "flip-over", x: "mirror-across", y: "mirror-down", Delete: "delete", Backspace: "delete" };
/** Keys for the drawings. A button that has the focus keeps its own. */
addEventListener("keydown", (e) => {
  if (shown.layout === "parts" || e.metaKey || e.ctrlKey || e.altKey || typing() || dialogOpen() || (/^( |Enter)$/.test(e.key) && document.activeElement?.matches("button, input"))) return;
  const arrow = ARROWS[e.key], by = e.shiftKey ? 10 : 1;
  // They move what is selected, or else the crosshair, and what that holds.
  if (arrow) (!there() && nudge(arrow[0] * by, arrow[1] * by)) || step(arrow[0] * by, arrow[1] * by);
  else if (e.key === "Enter") there() ? clickThere(e.shiftKey) : putHere();
  else if (PLAIN[e.key] ?? PLAIN[e.key.toLowerCase()]) commands[PLAIN[e.key] ?? PLAIN[e.key.toLowerCase()]!]!();
  else if (e.key.toLowerCase() === "b") use("select"), startBox();
  else if (e.key.toLowerCase() === "n") resize(e.shiftKey ? -1 : 1);
  else if (e.key === " ") hand(true);
  else return;
  e.preventDefault();
});
function hand(on: boolean): void {
  Pane.hand = on;
  document.body.classList.toggle("hand", on);
}
addEventListener("keyup", (e) => e.key === " " && hand(false));
addEventListener("blur", () => hand(false));

addEventListener("keydown", (e) => {
  if (e.key === "Escape") back();
  const bracket = (mac ? e.metaKey : e.ctrlKey) && e.shiftKey && e.code.startsWith("Bracket");
  if ((e.ctrlKey && e.key === "Tab") || bracket) {
    e.preventDefault();
    if (!dialogOpen()) cycle((bracket ? e.code === "BracketLeft" : e.shiftKey) ? -1 : 1);
    return;
  }
  if (mac || !e.ctrlKey || e.altKey) return;
  const key = e.key.toLowerCase(), command = (e.shiftKey && { a: "select-joined", f: "flip", m: "measure", z: "redo" }[key]) || KEYS[key];
  // A text field has its own undo.
  if (!command || (/do$|^select/.test(command) && typing())) return;
  e.preventDefault();
  commands[command]!();
});
if (!mac) for (const e of document.querySelectorAll<HTMLElement>("[title*='⌘']")) e.title = e.title.replace("⇧⌘", "Ctrl+Shift+").replace("⌘", "Ctrl+");
