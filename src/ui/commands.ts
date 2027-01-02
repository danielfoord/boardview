// The menu, the buttons and the keyboard.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Pane } from "../pane.ts";
import { commandFor, pressed } from "../commands.ts";
import type { Reach } from "../labels.ts";
import { themeButton } from "../theme.ts";
import type { Point } from "../types.ts";
import { offerUpdates } from "../updates.ts";
import { dialogOpen, inDialog } from "./ask.ts";
import { colourPictures, openChooser, swapSelected } from "./chooser.ts";
import { clickThere, pointerThere, step, there } from "./crosshair.ts";
import { $, log, mac } from "./dom.ts";
import { handIs } from "./doing.ts";
import { redo, save, undo } from "./edit.ts";
import { colourEditor } from "./editor.ts";
import { openField } from "./fields.ts";
import { field } from "./finder.ts";
import { choose, openFolder } from "./folder.ts";
import { look, showLayers } from "./layers.ts";
import { choice, hint, loadKeys, onKeys } from "./keys.ts";
import { showKinds } from "./kinds.ts";
import { current, flip, showLayout } from "./layout.ts";
import { openLibraries } from "./libraries.ts";
import { openLabel } from "./labels.ts";
import { load } from "./load.ts";
import { mover } from "./mover.ts";
import { openNewProject } from "./new-project.ts";
import { notice } from "./notice.ts";
import { openPage } from "./page-settings.ts";
import { openRename } from "./rename-net.ts";
import { selectAll, selectJoined, startBox } from "./pointer.ts";
import { drawDetail, select } from "./selection.ts";
import { addSheet, newSheet, removeSheet, renameSheet, shiftSheet } from "./sheet-list.ts";
import { askForSet, openShortcuts } from "./shortcuts.ts";
import { type Layout, page, panes, shown, tabs } from "./shown.ts";
import { openGroups, openOut, placeEntries } from "./buses.ts";
import { duplicate, duplicateAsArray } from "./clipboard.ts";
import { showStatus } from "./status.ts";
import { editSelectedFootprint } from "./footprint-editor.ts";
import { editSelected } from "./symbol-editor.ts";
import { colourDifference, openRenew } from "./renew.ts";
import { selectRows } from "./table.ts";
import { closeTab, cycle } from "./tabs.ts";
import { back, resize, stopEditing, switchBend, switchGrid, switchUnit, toggle, use } from "./tools.ts";
import "./versions.ts";
import { drawer } from "./wiring.ts";

const setTheme = themeButton($("#theme"), () => {
  page.theme = document.documentElement.dataset.theme === "light" ? "light" : "dark";
  showLayers();
  look();
  colourPictures();
  colourDifference();
  colourEditor();
});
const checkForUpdates = offerUpdates("BoardView", $(".finder"), "Installing closes every tab but the one in front.");

/** In a text field, undoing is about what was typed there. */
const typing = () => document.activeElement?.matches("input:not([type=checkbox]), select, textarea") ?? false;
const inField = (command: "undo" | "redo", other: () => void) => () => {
  if (typing()) document.execCommand(command);
  else if (page.canEdit && !dialogOpen()) other();
};
function setEditing(can: boolean): void {
  page.canEdit = can;
  stopEditing();
  showStatus();
  showKinds();
  look();
  drawDetail();
}
/** Whether the user has to be asked yet which shortcuts there are. */
let asks = false;
function askOnce(): void {
  if (!asks || !page.canEdit || dialogOpen()) return;
  asks = false;
  void askForSet();
}
void Promise.all([invoke<boolean>("only_look"), loadKeys()]).then(([only, chosen]) => {
  asks = !chosen;
  setEditing(!only);
  askOnce();
});
$("#editing").addEventListener("click", async () => {
  const onlyLook = page.canEdit;
  try {
    await invoke("set_only_look", { onlyLook });
  } catch (e) {
    return notice(String(e));
  }
  setEditing(!onlyLook);
  askOnce();
  log(onlyLook ? "only looks" : "can edit");
  // Rust takes in the files while they are read.
  for (const tab of tabs) void load(tab);
});

/** For what is selected in a drawing, if that can be changed now. */
const edits = (what: () => void) => () => void (page.canEdit && shown.layout !== "parts" && !typing() && !dialogOpen() && what());
const pickUp = (wires: boolean) =>
  edits(() => {
    if (mover.holds()) return;
    use("select");
    mover.take(wires, (pane) => pointerThere(pane) ?? pane.over);
  });

/** Whether a sheet shows, to draw on. */
const onSheet = (): boolean => shown.layout !== "board" && panes.schematic.doc !== null;

const label = (reach: Reach) => edits(() => onSheet() && void openLabel(reach));

/** Opens a field of what is selected, to type another value. */
const change = (name: string) => () => void (page.canEdit && !typing() && !dialogOpen() && openField(name));

const commands: Record<string, () => void> = {
  updates: () => void checkForUpdates(),
  shortcuts: () => openShortcuts((id) => commands[id]!()),
  "new-project": () => void openNewProject(),
  open: () => void choose(),
  reload: () => shown.folder && void openFolder(shown.folder.path),
  "close-tab": () => void (dialogOpen() || closeTab(shown)),
  "next-tab": () => void (dialogOpen() || cycle(1)),
  "previous-tab": () => void (dialogOpen() || cycle(-1)),
  save: () => void (page.canEdit && !dialogOpen() && save()),
  page: () => void openPage(),
  libraries: openLibraries,
  undo: inField("undo", () => void (mover.letGo() || drawer.back() || undo())),
  redo: inField("redo", redo),
  "select-all": () => (typing() ? void document.execCommand("selectAll") : dialogOpen() || (shown.layout === "parts" ? selectRows() : selectAll())),
  "select-none": () => void (typing() || dialogOpen() || select([])),
  box: () => {
    if (dialogOpen() || shown.layout === "parts") return;
    use("select");
    startBox();
  },
  "select-joined": () => dialogOpen() || shown.layout === "parts" || selectJoined(),
  move: pickUp(false),
  drag: pickUp(true),
  turn: edits(() => void mover.turn(90)),
  "turn-back": edits(() => void mover.turn(-90)),
  "flip-over": edits(() => void mover.flipOver()),
  "mirror-across": edits(() => void mover.mirror(false)),
  "mirror-down": edits(() => void mover.mirror(true)),
  "edit-value": change("Value"),
  "edit-reference": change("Reference"),
  "edit-footprint": change("Footprint"),
  "edit-part": edits(() => (current() === panes.schematic ? editSelected() : editSelectedFootprint())),
  swap: edits(swapSelected),
  renew: () => void (page.canEdit && openRenew()),
  delete: edits(() => void (drawer.back() || mover.remove())),
  place: edits(() => openChooser()),
  "place-power": edits(() => openChooser(true)),
  wire: edits(() => onSheet() && toggle("wire")),
  bus: edits(() => onSheet() && toggle("bus")),
  "bus-out": edits(() => onSheet() && void openOut()),
  "bus-entry": edits(() => onSheet() && placeEntries()),
  "bus-groups": () => void (typing() || openGroups()),
  "wire-side": edits(() => drawer.switchSide()),
  "wire-bend": edits(switchBend),
  "rename-net": () => void (page.canEdit && !typing() && !dialogOpen() && openRename()),
  label: label("sheet"),
  "label-all": label("all"),
  "label-above": label("above"),
  "label-class": label("class"),
  "no-connect": edits(() => onSheet() && toggle("no-connect")),
  "no-connect-unused": edits(() => void drawer.markUnused()),
  duplicate: edits(() => void duplicate()),
  array: edits(() => void duplicateAsArray()),
  "sheet-new": newSheet,
  "sheet-add": () => void addSheet(),
  "sheet-rename": () => renameSheet(),
  "sheet-up": () => shiftSheet(-1),
  "sheet-down": () => shiftSheet(1),
  "sheet-remove": () => void removeSheet(),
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
/** A dialog can have its own for some. In a text field the first ones are about what was typed there. */
const does = (id: string): void => void ((/^(undo|redo|select-all)$/.test(id) && typing()) || !inDialog(id) ? commands[id]?.() : undefined);
void listen<string>("menu", ({ payload }) => does(payload));
$("#open").addEventListener("click", () => commands.open!());
$("#empty .primary").addEventListener("click", () => commands.open!());
$("#new-project").addEventListener("click", () => commands["new-project"]!());
$("#tab-add").addEventListener("click", () => commands.open!());
$("#fit").addEventListener("click", () => commands.fit!());
$("#save").addEventListener("click", () => commands.save!());
$("#place").addEventListener("click", () => commands.place!());
$("#label").addEventListener("click", () => commands.label!());
for (const b of document.querySelectorAll<HTMLElement>("[data-tool-button]")) b.addEventListener("click", () => commands[b.dataset.toolButton!]!());
$("#shortcuts").addEventListener("click", () => commands.shortcuts!());
$("#unit").addEventListener("click", () => commands.unit!());
$("#undo").addEventListener("click", () => commands.undo!());
$("#redo").addEventListener("click", redo);
for (const b of document.querySelectorAll<HTMLElement>("[data-layout]")) b.addEventListener("click", () => showLayout(b.dataset.layout as Layout));
for (const b of document.querySelectorAll<HTMLElement>("[data-side]")) b.addEventListener("click", () => flip(b.dataset.side === "back"));

$("#updates").hidden = mac;
$("#updates").addEventListener("click", () => commands.updates!());
onKeys(showStatus);
onKeys(() => void ($("#grid").title = `The grid: finer${hint("grid-finer")}, coarser${hint("grid-coarser")}`));

function hand(on: boolean): void {
  Pane.hand = on;
  handIs(on);
  document.body.classList.toggle("hand", on);
}
addEventListener("keyup", (e) => e.key === " " && hand(false));
addEventListener("blur", () => hand(false));

const ARROWS: Record<string, Point> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
/** The keys in a drawing that always do the same. Whether it was one. A button that has the focus keeps its own. */
function steer(e: KeyboardEvent): boolean {
  const arrow = ARROWS[e.key], by = e.shiftKey ? 10 : 1;
  if (/^( |Enter)$/.test(e.key) && document.activeElement?.matches("button, input")) return false;
  // They move what is selected, or else the crosshair, and what that holds.
  if (arrow) (!there() && mover.nudge(arrow[0] * by, arrow[1] * by)) || step(arrow[0] * by, arrow[1] * by);
  else if (e.key === "Enter") there() ? clickThere(e.shiftKey) : drawer.endHere() || mover.putHere();
  else if (e.key === " " && !e.shiftKey) hand(true);
  else return false;
  return true;
}

addEventListener("keydown", (e) => {
  // A dialog has its own.
  if (e.key === "Escape") return dialogOpen() ? undefined : back();
  const keys = pressed(e, mac), types = !/\b(Mod|Ctrl|Alt)\+|^(Shift\+)?F\d+$/.test(keys ?? "");
  if (!keys) return;
  // Single keys are for a text field, or for the table, which begins to type with them.
  if (types && (typing() || dialogOpen() || shown.layout === "parts")) return;
  if (types && steer(e)) return e.preventDefault();
  const command = commandFor(keys, current() === panes.schematic ? "schematic" : "board", choice, mac);
  if (!command) return;
  // A text field has its own undo.
  if (/^(undo|redo|select-all)$/.test(command.id) && typing()) return;
  e.preventDefault();
  does(command.id);
});
