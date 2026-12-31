// The menu, the buttons and the keyboard.

import { listen } from "@tauri-apps/api/event";
import type { Pane } from "../pane.ts";
import { themeButton } from "../theme.ts";
import { offerUpdates } from "../updates.ts";
import { $ } from "./dom.ts";
import { field } from "./finder.ts";
import { choose, openFolder } from "./folder.ts";
import { look, showLayers } from "./layers.ts";
import { flip, showLayout } from "./layout.ts";
import { select } from "./selection.ts";
import { type Layout, page, panes, shown } from "./shown.ts";
import { closeTab, cycle } from "./tabs.ts";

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
/** Such as the one for updates: the tabs are behind it. */
const dialogOpen = () => document.querySelector("dialog[open]") !== null;

const commands: Record<string, () => void> = {
  updates: () => void checkForUpdates(),
  open: () => void choose(),
  reload: () => shown.folder && void openFolder(shown.folder.path),
  "close-tab": () => dialogOpen() || closeTab(shown),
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
for (const b of document.querySelectorAll<HTMLElement>("[data-layout]")) b.addEventListener("click", () => showLayout(b.dataset.layout as Layout));
for (const b of document.querySelectorAll<HTMLElement>("[data-side]")) b.addEventListener("click", () => flip(b.dataset.side === "back"));

// On macOS the menu has these.
const KEYS: Record<string, string> = { o: "open", r: "reload", w: "close-tab", f: "find", 1: "show-board", 2: "show-schematic", 3: "show-both", "=": "zoom-in", "+": "zoom-in", "-": "zoom-out", 0: "fit" };
const mac = navigator.platform.startsWith("Mac");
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
  const command = e.shiftKey && e.key.toLowerCase() === "f" ? "flip" : KEYS[e.key.toLowerCase()];
  if (!command) return;
  e.preventDefault();
  commands[command]!();
});
if (!mac) for (const e of document.querySelectorAll<HTMLElement>("[title*='⌘']")) e.title = e.title.replace("⇧⌘", "Ctrl+Shift+").replace("⌘", "Ctrl+");
