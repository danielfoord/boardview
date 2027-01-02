// Copy, cut, paste and duplicate. What is on the clipboard is text as KiCad has it, which the app makes and reads.

import { invoke } from "@tauri-apps/api/core";
import { steps } from "../array.ts";
import { called } from "../kinds.ts";
import type { Copy } from "../mover.ts";
import type { Pane } from "../pane.ts";
import type { Some } from "../placing.ts";
import { readPasted } from "../project.ts";
import type { Step } from "../steps.ts";
import type { Doc, Piece } from "../types.ts";
import { partName } from "../unplaced.ts";
import { askArrangement } from "./arrange.ts";
import { dialogOpen } from "./ask.ts";
import { $, el, log } from "./dom.ts";
import { finished } from "./edit.ts";
import { current } from "./layout.ts";
import { mover, onPastingChange } from "./mover.ts";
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
  const { pane, pieces } = mover.chosen(), all = cut ? mover.free(pieces) : pieces;
  if (tab !== shown || !all.length) return;
  try {
    await invoke("set_clipboard", { text: await textOf(pane, all) });
    log(`copied: ${all.length}`);
    if (cut && tab === shown) await mover.remove();
  } catch (e) {
    notice(String(e), tab);
  }
}

/** What is being pasted, to make it again in another way. */
interface Pasting extends Some {
  tab: Tab;
  pane: Pane;
  doc: Doc;
  keep: boolean;
  /** What each copy is away from the first one. */
  steps: Step[][];
}
let now: Pasting | null = null;

/** Where the sheet of a drawing is used, this one first. */
export const usesOf = (tab: Tab, doc: Doc): string[] => (doc.schematic ? [doc, ...tab.project!.sheets.filter((s) => s.file === doc.file && s !== doc)].map((s) => s.path) : []);

/** Has the app give it new ids and references, each of several copies its own. */
async function ready({ tab, doc, text, name, faces, grip, keep, steps }: Omit<Pasting, "pane">): Promise<Copy[]> {
  const all = await invoke<string[]>("prepare_paste", { project: tab.path, file: doc.file, text, sheets: usesOf(tab, doc), keep, times: steps.length });
  return all.map((text, n) => {
    const own = readPasted(text, doc, tab.project!), [part, ...more] = own.parts;
    return { text, doc: own, steps: steps[n]!, name: name ?? (part && !more.length && own.pieces.size === 1 ? partName(part) : undefined), ...(faces && { faces }), ...(grip && { grip }) };
  });
}

/** Where it can go: on the board that shows, or on the sheet. */
function fitting(text: string): Pane {
  const pane = /^\s*\((kicad_pcb|footprint)\s/.test(text) ? panes.board : panes.schematic;
  return shown.layout === "both" && pane.doc ? pane : current();
}

/** Has it hang on the pointer. With `next` it is placed, and then the next one, or nothing more if that is null. */
export async function paste(what: string | Some, on?: Pane, next?: ((placed: Piece[]) => Promise<Some | null>) | null): Promise<void> {
  if (!page.canEdit) return;
  if (shown.mine) return notice("This is the version on the disk. Go back to yours to change something.");
  const some = typeof what === "string" ? { text: what } : what, tab = shown, pane = on ?? fitting(some.text), { doc } = pane;
  if (!doc) return;
  await finished();
  try {
    const mine: Pasting = { ...some, tab, pane, doc: pane.doc ?? doc, keep: false, steps: [[]] }, copies = await ready(mine);
    if (tab !== shown || pane.doc !== mine.doc) return;
    now = mine;
    await mover.hold(pane, copies, pane.over, next === undefined ? "Paste" : "Place", next && (async (placed) => {
      const other = await next(placed);
      if (!other || tab !== shown || !pane.doc) return null;
      const then: Pasting = { ...mine, name: undefined, choices: null, ...other, doc: pane.doc }, copies = await ready(then);
      now = then;
      return copies;
    }));
  } catch (e) {
    notice(String(e), tab);
  }
}

/** Has something else hang there, as the other one does. */
export async function placeOther(some: Some): Promise<void> {
  if (!now) return;
  now = { ...now, name: undefined, choices: null, ...some };
  await again(now);
}

/** The same again, next to what is selected. The clipboard stays as it is. */
export async function duplicate(): Promise<void> {
  await finished();
  const { pane, pieces } = mover.chosen();
  if (!pieces.length || !pane.doc) return;
  try {
    await paste(await textOf(pane, pieces), pane);
  } catch (e) {
    notice(String(e));
  }
}

/** Asks how they are to be, with more room than one needs as a suggestion. */
function arrangement(doc: Doc, pieces: readonly Piece[]) {
  const { size, grid } = mover.room(doc, pieces), [right, down] = size.map((v) => (Math.floor(v / grid) + 1) * grid) as [number, number];
  return askArrangement(right, down, doc.schematic);
}

/** What is selected is the first one, and the others are put beside it. */
export async function duplicateAsArray(): Promise<void> {
  if (mover.holds()) return now ? arrangePasted() : undefined;
  await finished();
  const tab = shown, { pane, pieces } = mover.chosen(), { doc } = pane;
  if (!pieces.length || !doc) return;
  const how = await arrangement(doc, pieces);
  if (!how || tab !== shown || pane.doc !== doc) return;
  try {
    const text = await textOf(pane, pieces), [, ...rest] = steps(how, mover.room(doc, pieces).first);
    await mover.putAtOnce(pane, await ready({ tab, doc, text, keep: false, steps: rest }));
  } catch (e) {
    notice(String(e), tab);
  }
}

async function arrangePasted(): Promise<void> {
  const mine = now;
  if (!mine) return;
  const how = await arrangement(mine.doc, mover.held());
  if (!how || mine !== now) return;
  mine.steps = steps(how, mover.grip());
  await again(mine);
}

/** Makes what hangs on the pointer again. */
async function again(mine: Pasting): Promise<void> {
  try {
    const copies = await ready(mine);
    if (mine !== now) return;
    mover.holdOthers(copies);
    sayWhat(mover.held(), copies);
  } catch (e) {
    notice(String(e), mine.tab);
  }
}

const which = $<HTMLSelectElement>("#pasting-which");
function sayWhat(pieces: readonly Piece[], copies: readonly Copy[]): void {
  const choices = now?.choices;
  $("#pasting-what").textContent = `${copies.length > 1 ? `${copies.length} × ` : ""}${copies[0]?.name ?? called(pieces)}`;
  which.hidden = !choices;
  // One of these is enough, and a unit that belongs to a part is there only once.
  $("#pasting-what").hidden = $("#pasting-array").hidden = !!choices;
  if (!choices) return;
  which.replaceChildren(...choices.all.map(([value, name]) => el("option", { value }, name)));
  which.value = choices.chosen;
}
which.addEventListener("change", () => {
  now?.choices?.choose(which.value);
  which.blur();
});
const keep = $<HTMLInputElement>("#pasting-keep");
onPastingChange((pieces, verb, copies) => {
  $("#pasting").hidden = !pieces;
  if (!pieces) return void (now = null);
  keep.checked = false;
  // Only parts have them.
  keep.closest("label")!.hidden = verb === "Place" || ![...pieces].some((p) => p.ref);
  sayWhat([...pieces], copies ?? []);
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
for (const name of ["beforecopy", "beforecut", "beforepaste"]) addEventListener(name, (e) => elsewhere() || (name !== "beforepaste" && !mover.chosen().pieces.length) || e.preventDefault());
for (const name of ["copy", "cut"] as const)
  addEventListener(name, (e) => {
    if (elsewhere() || !mover.chosen().pieces.length) return;
    e.preventDefault();
    if (name === "copy" || page.canEdit) void copy(name === "cut");
  });
addEventListener("paste", (e) => {
  if (elsewhere()) return;
  e.preventDefault();
  void paste(e.clipboardData?.getData("text/plain") ?? "");
});
