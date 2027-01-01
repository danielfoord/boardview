// The list of the sheets: which one shows, and adding, naming, ordering and removing them.

import { open } from "@tauri-apps/plugin-dialog";
import { beside, type Place, placeAt, usesOf } from "../sheets.ts";
import type { Doc } from "../types.ts";
import { ask, dialogOpen } from "./ask.ts";
import { $, el } from "./dom.ts";
import { change } from "./edit.ts";
import { showLayout } from "./layout.ts";
import { onSheets } from "./load.ts";
import { notice } from "./notice.ts";
import { popup } from "./popup.ts";
import { showSheet } from "./selection.ts";
import { page, sheet, shown, type Tab } from "./shown.ts";

const list = $("#sheets");
const sheetsOf = (tab: Tab): Doc[] => tab.project?.sheets ?? [];
const fileOf = (s: Doc) => s.file.slice(s.file.lastIndexOf("/") + 1);

/** Does it, and says if it can't be. `then` gets the sheets that are new. */
async function does(command: string, args: Record<string, unknown>, then?: (added: Doc[]) => void): Promise<void> {
  const tab = shown, before = new Set(sheetsOf(tab).map((s) => s.path)), why = await change(tab, command, args);
  if (why) return notice(why, tab);
  if (tab === shown) then?.(sheetsOf(tab).filter((s) => !before.has(s.path)));
}
function bring(s: Doc): void {
  if (shown.layout === "parts" || shown.layout === "board") showLayout("schematic");
  showSheet(s);
}

/** A name that is typed in the place of `row`, or at the end of the list. There `name` is only proposed. */
function askName(row: HTMLElement | null, name: string, label: string, then: (name: string) => void): void {
  const input = Object.assign(el("input", { class: "naming", "aria-label": label, placeholder: label, autocomplete: "off", spellcheck: "false" }) as HTMLInputElement, { value: name });
  let done = false;
  const end = (keep: boolean) => {
    if (done) return;
    done = true;
    const now = input.value.trim();
    if (row) input.replaceWith(row);
    else input.remove();
    if (keep && now && !(row && now === name)) then(now);
  };
  input.addEventListener("keydown", (e) => {
    if (e.key !== "Enter" && e.key !== "Escape") return;
    e.preventDefault();
    e.stopPropagation();
    end(e.key === "Enter");
  });
  input.addEventListener("blur", () => end(true));
  if (row) row.replaceWith(input);
  else list.append(input);
  input.scrollIntoView({ block: "nearest" });
  input.focus();
  input.select();
}

const can = () => page.canEdit && !dialogOpen() && !!shown.project;
export function newSheet(): void {
  if (can()) askName(null, "", "Name of the sheet", (title) => void does("add_sheet", { title, file: null }, ([added]) => added && bring(added)));
}
export async function addSheet(): Promise<void> {
  if (!can()) return;
  const tab = shown, file = await open({ title: "Add a sheet (.kicad_sch)", defaultPath: tab.path.replace(/[\\/][^\\/]*$/, ""), filters: [{ name: "Sheets", extensions: ["kicad_sch"] }] });
  if (file && tab === shown) askName(null, file.replace(/^.*[\\/]|\.kicad_sch$/g, ""), "Name of the sheet", (title) => void does("add_sheet", { title, file }, ([added]) => added && bring(added)));
}
export function renameSheet(s = sheet()): void {
  const row = [...list.children].find((r) => (r as HTMLElement).dataset.path === s?.path) as HTMLElement | undefined;
  if (can() && s && row) askName(row, s.title, "Name of the sheet", (title) => void does("rename_sheet", { path: s.path, title }));
}
/** By one place up or down, among those beside it. */
export function shiftSheet(by: 1 | -1, s = sheet()): void {
  if (!can() || !s) return;
  const all = beside(sheetsOf(shown), s), to = all.indexOf(s) + by;
  if (to >= 0 && to < all.length) void does("move_sheet", { path: s.path, to });
}
export async function removeSheet(s = sheet()): Promise<void> {
  if (!can() || !s) return;
  const tab = shown, above = sheetsOf(tab).find((o) => o.path === s.path.slice(0, s.path.lastIndexOf("/"))), once = usesOf(sheetsOf(tab), s) === 1, parts = new Set(s.parts.map((p) => p.ref)).size;
  // KiCad looks for the file with the name of the project, and asks for it if it isn't there.
  const own = s.file === tab.path.replaceAll("\\", "/").replace(/\.kicad_pro$/, ".kicad_sch");
  const text = `${above ? `It goes from the sheet ${above.title}` : "It is no longer a part of the project"}${parts ? `, with ${parts === 1 ? "the part" : `the ${parts} parts`} on it` : ""}. Its file, ${fileOf(s)}, stays where it is${!once ? " and is still used" : own ? ": KiCad needs it to open the project" : ", unless you delete that too"}.`;
  const answer = await ask<"file" | "keep">(`Remove the sheet ${s.title}?`, text, once && !own ? { file: "Delete the File Too", keep: "Remove" } : ({ keep: "Remove" } as Record<"file" | "keep", string>));
  if (answer && tab === shown) await does("remove_sheet", { path: s.path, withFile: answer === "file" });
}

function menuOf(s: Doc, at: HTMLElement): void {
  const all = beside(sheetsOf(shown), s), n = all.indexOf(s), only = s.depth === 0 && all.length === 1;
  popup(at, [
    { label: "Rename", then: () => renameSheet(s) },
    { label: "Move Up", off: n === 0, then: () => shiftSheet(-1, s) },
    { label: "Move Down", off: n === all.length - 1, then: () => shiftSheet(1, s) },
    null,
    { label: "Remove…", off: only, then: () => void removeSheet(s) },
  ]);
}

/** Takes a sheet to another place among those beside it, with the pointer. */
function carry(e: PointerEvent, s: Doc, row: HTMLElement): void {
  if (e.button || !can()) return;
  const all = beside(sheetsOf(shown), s), rows = [...list.children] as HTMLElement[], from = e.clientY;
  // From the top of each to the end of those on it.
  const places: Place[] = all.map((o) => {
    const inside = rows.filter((r) => r.dataset.path === o.path || r.dataset.path?.startsWith(`${o.path}/`)).map((r) => r.getBoundingClientRect());
    return { top: inside[0]!.top, bottom: inside.at(-1)!.bottom };
  });
  const line = el("div", { class: "drop" });
  let to: number | null = null;
  const move = (e: PointerEvent) => {
    if (to === null && Math.abs(e.clientY - from) < 5) return;
    row.classList.add("carried");
    const was = all.indexOf(s), at = placeAt(places, e.clientY);
    to = at > was ? at - 1 : at;
    line.style.top = `${(at < places.length ? places[at]!.top : places.at(-1)!.bottom) - list.getBoundingClientRect().top}px`;
    list.append(line);
  };
  const end = (e: Event) => {
    removeEventListener("pointermove", move);
    for (const name of ["pointerup", "pointercancel"]) removeEventListener(name, end);
    line.remove();
    row.classList.remove("carried");
    if (to === null) return;
    // It was no click on the sheet then.
    const stop = (c: Event) => c.stopPropagation();
    addEventListener("click", stop, { capture: true, once: true });
    setTimeout(() => removeEventListener("click", stop, true));
    if (e.type === "pointerup" && to !== all.indexOf(s)) void does("move_sheet", { path: s.path, to });
  };
  addEventListener("pointermove", move);
  for (const name of ["pointerup", "pointercancel"]) addEventListener(name, end);
}

/** Lists them, with the one that shows. */
function showSheets(sheets: readonly Doc[]): void {
  const edits = page.canEdit && !!shown.project;
  $("#sheets-head").hidden = !edits && sheets.length < 2;
  $("#sheet-add").hidden = !edits;
  list.replaceChildren(
    ...(!edits && sheets.length < 2 ? [] : sheets).map((s) => {
      const b = el("button", { "data-sheet": s.path, title: `${fileOf(s)}, page ${s.pageNumber}` }, el("span", { class: "name" }, s.title), el("span", { class: "muted" }, s.pageNumber));
      const row = el("div", { class: "sheet", "data-path": s.path }, b);
      b.style.paddingLeft = `${12 + 12 * s.depth}px`;
      b.toggleAttribute("aria-current", s.path === shown.sheet);
      b.addEventListener("click", () => {
        if (shown.layout === "parts") showLayout("schematic");
        showSheet(s);
      });
      if (!edits) return row;
      const more = el("button", { type: "button", class: "more", "aria-label": `More for ${s.title}`, "aria-haspopup": "menu", title: "Rename, move or remove" }, "⋯");
      more.addEventListener("click", () => menuOf(s, more));
      b.addEventListener("dblclick", () => renameSheet(s));
      b.addEventListener("pointerdown", (e) => carry(e, s, row));
      row.addEventListener("contextmenu", (e) => {
        e.preventDefault();
        menuOf(s, more);
      });
      row.append(more);
      return row;
    }),
  );
}
onSheets(showSheets);
$("#sheet-add").addEventListener("click", () => {
  popup($("#sheet-add"), [
    { label: "New Sheet", then: newSheet },
    { label: "From a File…", then: () => void addSheet() },
  ]);
});
