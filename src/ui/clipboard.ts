// Copy, cut, paste and duplicate. What is on the clipboard is text as KiCad has it, which the app makes and reads.

import { invoke } from "@tauri-apps/api/core";
import { steps } from "../array.ts";
import { called } from "../kinds.ts";
import type { Pane } from "../pane.ts";
import { readPasted } from "../project.ts";
import type { Step } from "../steps.ts";
import type { Doc, Piece } from "../types.ts";
import { askArrangement } from "./arrange.ts";
import { dialogOpen } from "./ask.ts";
import { $, log } from "./dom.ts";
import { finished } from "./edit.ts";
import { current } from "./layout.ts";
import { chosen, type Copy, free, gripOf, held, hold, holdOthers, holds, onPastingChange, putAtOnce, remove, roomOf } from "./mover.ts";
import { notice } from "./notice.ts";
import { page, panes, shown, type Tab } from "./shown.ts";

/** Fails with what the user should know. */
async function textOf(pane: Pane, pieces: readonly Piece[]): Promise<string> {
  const doc = pane.doc!;
  return invoke<string>("copy", { project: shown.path, file: doc.file, ids: pieces.map((p) => p.id), sheet: doc.schematic ? doc.path : "" });
}

/** Puts what is selected on the clipboard, and with `cut` takes it off the drawing. */
async function copy(cut: boolean): Promise<void> {
  const tab = shown;
  await finished();
  const { pane, pieces } = chosen(), all = cut ? free(pieces) : pieces;
  if (tab !== shown || !all.length) return;
  try {
    await invoke("set_clipboard", { text: await textOf(pane, all) });
    log(`copied: ${all.length}`);
    if (cut && tab === shown) await remove();
  } catch (e) {
    notice(String(e), tab);
  }
}

/** What is being pasted, to make it again in another way. */
interface Pasting {
  tab: Tab;
  pane: Pane;
  doc: Doc;
  text: string;
  keep: boolean;
  /** What each copy is away from the first one. */
  steps: Step[][];
}
let now: Pasting | null = null;

/** Has the app give it new ids and references, each of several copies its own. */
async function ready({ tab, doc, text, keep, steps }: Omit<Pasting, "pane">): Promise<Copy[]> {
  const sheets = doc.schematic ? [doc, ...tab.project!.sheets.filter((s) => s.file === doc.file && s !== doc)].map((s) => s.path) : [];
  const all = await invoke<string[]>("prepare_paste", { project: tab.path, file: doc.file, text, sheets, keep, times: steps.length });
  return all.map((text, n) => ({ text, doc: readPasted(text, doc, tab.project!), steps: steps[n]! }));
}

/** Where it can go: on the board that shows, or on the sheet. */
function fitting(text: string): Pane {
  const pane = /^\s*\((kicad_pcb|footprint)\s/.test(text) ? panes.board : panes.schematic;
  return shown.layout === "both" && pane.doc ? pane : current();
}

/** Has it hang on the pointer. `verb` is what is done with it. */
export async function paste(text: string, on?: Pane, verb?: "Place"): Promise<void> {
  if (!page.canEdit) return;
  if (shown.mine) return notice("This is the version on the disk. Go back to yours to change something.");
  const tab = shown, pane = on ?? fitting(text), { doc } = pane;
  if (!doc) return;
  await finished();
  try {
    const mine: Pasting = { tab, pane, doc: pane.doc ?? doc, text, keep: false, steps: [[]] }, copies = await ready(mine);
    if (tab !== shown || pane.doc !== mine.doc) return;
    await hold(pane, copies, pane.over, verb);
    now = mine;
  } catch (e) {
    notice(String(e), tab);
  }
}

/** The same again, next to what is selected. The clipboard stays as it is. */
export async function duplicate(): Promise<void> {
  await finished();
  const { pane, pieces } = chosen();
  if (!pieces.length || !pane.doc) return;
  try {
    await paste(await textOf(pane, pieces), pane);
  } catch (e) {
    notice(String(e));
  }
}

/** Asks how they are to be, with more room than one needs as a suggestion. */
function arrangement(doc: Doc, pieces: readonly Piece[]) {
  const { size, grid } = roomOf(doc, pieces), [right, down] = size.map((v) => (Math.floor(v / grid) + 1) * grid) as [number, number];
  return askArrangement(right, down, doc.schematic);
}

/** What is selected is the first one, and the others are put beside it. */
export async function duplicateAsArray(): Promise<void> {
  if (holds()) return now ? arrangePasted() : undefined;
  await finished();
  const tab = shown, { pane, pieces } = chosen(), { doc } = pane;
  if (!pieces.length || !doc) return;
  const how = await arrangement(doc, pieces);
  if (!how || tab !== shown || pane.doc !== doc) return;
  try {
    const text = await textOf(pane, pieces), [, ...rest] = steps(how, roomOf(doc, pieces).first);
    await putAtOnce(pane, await ready({ tab, doc, text, keep: false, steps: rest }));
  } catch (e) {
    notice(String(e), tab);
  }
}

async function arrangePasted(): Promise<void> {
  const mine = now;
  if (!mine) return;
  const how = await arrangement(mine.doc, held());
  if (!how || mine !== now) return;
  mine.steps = steps(how, gripOf());
  await again(mine);
}

/** Makes what hangs on the pointer again. */
async function again(mine: Pasting): Promise<void> {
  try {
    const copies = await ready(mine);
    if (mine !== now) return;
    holdOthers(copies);
    sayWhat(held(), copies.length);
  } catch (e) {
    notice(String(e), mine.tab);
  }
}

const sayWhat = (pieces: readonly Piece[], times: number) => void ($("#pasting-what").textContent = `${times > 1 ? `${times} × ` : ""}${called(pieces)}`);
const keep = $<HTMLInputElement>("#pasting-keep");
onPastingChange((pieces, verb) => {
  $("#pasting").hidden = !pieces;
  if (!pieces) return void (now = null);
  keep.checked = false;
  // Only parts have them.
  keep.closest("label")!.hidden = verb === "Place" || ![...pieces].some((p) => p.ref);
  sayWhat([...pieces], 1);
});
keep.addEventListener("change", () => {
  if (!now) return;
  now.keep = keep.checked;
  keep.blur();
  void again(now);
});
$("#pasting-array").addEventListener("click", () => void arrangePasted());

/** In a text field, and with text selected on the page, they are about that. The table of parts has nothing to copy yet. */
const elsewhere = () => shown.layout === "parts" || (document.activeElement?.matches("input:not([type=checkbox]), select") ?? false) || dialogOpen() || !!getSelection()?.toString();
// The menu has them on only if the page says so beforehand.
for (const name of ["beforecopy", "beforecut", "beforepaste"]) addEventListener(name, (e) => elsewhere() || (name !== "beforepaste" && !chosen().pieces.length) || e.preventDefault());
for (const name of ["copy", "cut"] as const)
  addEventListener(name, (e) => {
    if (elsewhere() || !chosen().pieces.length) return;
    e.preventDefault();
    if (name === "copy" || page.canEdit) void copy(name === "cut");
  });
addEventListener("paste", (e) => {
  if (elsewhere()) return;
  e.preventDefault();
  void paste(e.clipboardData?.getData("text/plain") ?? "");
});
