// The menu, the buttons and the keyboard.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Pane } from "../pane.ts";
import { themeButton } from "../theme.ts";
import { offerUpdates } from "../updates.ts";
import { dialogOpen } from "./ask.ts";
import { $, log, mac } from "./dom.ts";
import { redo, save, undo } from "./edit.ts";
import { field } from "./finder.ts";
import { choose, openFolder } from "./folder.ts";
import { look, showLayers } from "./layers.ts";
import { flip, showLayout } from "./layout.ts";
import { load } from "./load.ts";
import { notice } from "./notice.ts";
import { drawDetail, select } from "./selection.ts";
import { type Layout, page, panes, shown, tabs } from "./shown.ts";
import { showStatus } from "./status.ts";
import { closeTab, cycle } from "./tabs.ts";
import "./versions.ts";

let used: Pane = panes.board;
for (const pane of Object.values(panes)) $(pane === panes.board ? "#board" : "#schematic").addEventListener("pointerdown", () => (used = pane));

/** The drawing that was used last, if it shows. */
const current = () => (shown.layout === "both" ? used : panes[shown.layout]);

const setTheme = themeButton($("#theme"), () => {
  page.theme = document.documentElement.dataset.theme === "light" ? "light" : "dark";
  showLayers();
  look();
});
const checkForUpdates = offerUpdates("BoardView", $(".finder"), "Installing closes every tab but the one in front.");

/** In a text field, undoing is about what was typed there. */
const typing = () => document.activeElement?.matches("input:not([type=checkbox])") ?? false;
const inField = (command: "undo" | "redo", other: () => void) => () => {
  if (typing()) document.execCommand(command);
  else if (page.canEdit && !dialogOpen()) other();
};
function setEditing(can: boolean): void {
  page.canEdit = can;
  showStatus();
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

const commands: Record<string, () => void> = {
  updates: () => void checkForUpdates(),
  open: () => void choose(),
  reload: () => shown.folder && void openFolder(shown.folder.path),
  "close-tab": () => void (dialogOpen() || closeTab(shown)),
  save: () => void (page.canEdit && !dialogOpen() && save()),
  undo: inField("undo", undo),
  redo: inField("redo", redo),
  find: () => field.focus(),
  "show-board": () => showLayout("board"),
  "show-schematic": () => showLayout("schematic"),
  "show-both": () => showLayout("both"),
  "zoom-in": () => current().zoom(1.4),
  "zoom-out": () => current().zoom(1 / 1.4),
  fit: () => Object.values(panes).forEach((p) => p.fit()),
  flip: () => flip(!shown.flipped),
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
$("#undo").addEventListener("click", undo);
$("#redo").addEventListener("click", redo);
for (const b of document.querySelectorAll<HTMLElement>("[data-layout]")) b.addEventListener("click", () => showLayout(b.dataset.layout as Layout));
for (const b of document.querySelectorAll<HTMLElement>("[data-side]")) b.addEventListener("click", () => flip(b.dataset.side === "back"));

// On macOS the menu has these.
const KEYS: Record<string, string> = { o: "open", r: "reload", w: "close-tab", s: "save", z: "undo", y: "redo", f: "find", 1: "show-board", 2: "show-schematic", 3: "show-both", "=": "zoom-in", "+": "zoom-in", "-": "zoom-out", 0: "fit" };
$("#updates").hidden = mac;
$("#updates").addEventListener("click", () => commands.updates!());

addEventListener("keydown", (e) => {
  if (e.key === "Escape") select(null);
  const bracket = (mac ? e.metaKey : e.ctrlKey) && e.shiftKey && e.code.startsWith("Bracket");
  if ((e.ctrlKey && e.key === "Tab") || bracket) {
    e.preventDefault();
    if (!dialogOpen()) cycle((bracket ? e.code === "BracketLeft" : e.shiftKey) ? -1 : 1);
    return;
  }
  if (mac || !e.ctrlKey || e.altKey) return;
  const key = e.key.toLowerCase(), command = (e.shiftKey && { f: "flip", z: "redo" }[key]) || KEYS[key];
  // A text field has its own undo.
  if (!command || (/do$/.test(command) && typing())) return;
  e.preventDefault();
  commands[command]!();
});
if (!mac) for (const e of document.querySelectorAll<HTMLElement>("[title*='⌘']")) e.title = e.title.replace("⇧⌘", "Ctrl+Shift+").replace("⌘", "Ctrl+");
