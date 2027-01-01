// What can be undone, which tabs have changes that aren't saved, and which files another program has changed meanwhile.

import { invoke } from "@tauri-apps/api/core";
import { listed } from "../parts.ts";
import { $, mac } from "./dom.ts";
import { type Offer, page, shown } from "./shown.ts";

export const fileName = (path: string) => path.split(/[\\/]/).at(-1)!;
const keysOf = (keys: string) => (mac ? keys : keys.replace("⇧⌘", "Ctrl+Shift+").replace("⌘", "Ctrl+"));

const MOST = 3;

function lost({ when, names, changed }: Offer): string {
  const at = new Intl.DateTimeFormat("en-GB", { dateStyle: "medium", timeStyle: "short" }).format(when), all = [...new Set(names)], more = all.length - MOST;
  const what = all.slice(0, MOST).join(", ") + (more > 0 ? ` and ${more} more` : "");
  const since = changed.length ? ` ${listed(changed.map(fileName))} ${changed.length > 1 ? "have" : "has"} changed since, so you can compare and choose after restoring.` : "";
  return `BoardView ended on ${at} before this was saved: ${what}.${since}`;
}

/** Call after something has changed, and when another tab comes to the front. */
export function showStatus(tab = shown): void {
  const { undo, redo, unsaved, changed, unfilled } = tab.status;
  tab.el.querySelector<HTMLElement>(".unsaved")?.toggleAttribute("hidden", !unsaved.length);
  if (tab !== shown) return;
  const switched = $("#editing");
  switched.setAttribute("aria-pressed", String(page.canEdit));
  switched.setAttribute("aria-label", "Editing");
  switched.title = page.canEdit ? "Editing is on. Click to only look." : "You can only look. Click to edit.";
  $("#history").hidden = !page.canEdit;
  $("#unfilled").hidden = !unfilled.length;
  $("#changed").hidden = !changed.length;
  $("#changed span").textContent = `Another program has changed ${listed(changed.map(fileName))}, and you have changes that aren't saved. Look at both, and choose the one to go on with.`;
  for (const b of document.querySelectorAll<HTMLElement>("[data-version]")) b.setAttribute("aria-pressed", String((b.dataset.version === "theirs") === !!tab.mine));
  const { offer } = tab;
  $("#left").hidden = !offer || !!unsaved.length;
  if (offer) $("#left span").textContent = lost(offer);
  const save = $<HTMLButtonElement>("#save");
  save.disabled = !unsaved.length || !!changed.length;
  save.title = `Save (${keysOf("⌘S")})`;
  for (const [id, label, name, keys] of [["undo", "Undo", undo, "⌘Z"], ["redo", "Redo", redo, "⇧⌘Z"]] as const) {
    const b = $<HTMLButtonElement>(`#${id}`), about = name ? `${label} ${name}` : label;
    b.disabled = !name;
    b.title = `${about} (${keysOf(keys)})`;
    b.setAttribute("aria-label", about);
  }
  if (mac) void invoke("show_editing", { undo, redo, onlyLook: !page.canEdit });
}
