// What can be undone, which tabs have changes that aren't saved, and which files another program has changed meanwhile.

import { invoke } from "@tauri-apps/api/core";
import { listed } from "../parts.ts";
import { $, mac } from "./dom.ts";
import { page, shown } from "./shown.ts";

export const fileName = (path: string) => path.split(/[\\/]/).at(-1)!;
const keysOf = (keys: string) => (mac ? keys : keys.replace("⇧⌘", "Ctrl+Shift+").replace("⌘", "Ctrl+"));

/** Call after something has changed, and when another tab comes to the front. */
export function showStatus(tab = shown): void {
  const { undo, redo, unsaved, changed } = tab.status;
  tab.el.querySelector<HTMLElement>(".unsaved")?.toggleAttribute("hidden", !unsaved.length);
  if (tab !== shown || !page.canEdit) return;
  $("#history").hidden = false;
  $("#changed").hidden = !changed.length;
  $("#changed span").textContent = `Another program has changed ${listed(changed.map(fileName))}, and you have changes that aren't saved. Look at both, and choose the one to go on with.`;
  for (const b of document.querySelectorAll<HTMLElement>("[data-version]")) b.setAttribute("aria-pressed", String((b.dataset.version === "theirs") === !!tab.mine));
  const save = $<HTMLButtonElement>("#save");
  save.disabled = !unsaved.length || !!changed.length;
  save.title = `Save (${keysOf("⌘S")})`;
  for (const [id, label, name, keys] of [["undo", "Undo", undo, "⌘Z"], ["redo", "Redo", redo, "⇧⌘Z"]] as const) {
    const b = $<HTMLButtonElement>(`#${id}`), about = name ? `${label} ${name}` : label;
    b.disabled = !name;
    b.title = `${about} (${keysOf(keys)})`;
    b.setAttribute("aria-label", about);
  }
  if (mac) void invoke("show_undo", { undo, redo });
}
