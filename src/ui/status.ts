// What can be undone, and which tabs have changes that aren't saved.

import { invoke } from "@tauri-apps/api/core";
import { $, mac } from "./dom.ts";
import { page, shown } from "./shown.ts";

/** Call after something has changed, and when another tab comes to the front. */
export function showStatus(tab = shown): void {
  const { undo, redo, unsaved } = tab.status;
  tab.el.querySelector<HTMLElement>(".unsaved")?.toggleAttribute("hidden", !unsaved.length);
  if (tab !== shown || !page.canEdit) return;
  $("#history").hidden = false;
  for (const [id, label, name, keys] of [["undo", "Undo", undo, "⌘Z"], ["redo", "Redo", redo, "⇧⌘Z"]] as const) {
    const b = $<HTMLButtonElement>(`#${id}`), about = name ? `${label} ${name}` : label;
    b.disabled = !name;
    b.title = `${about} (${mac ? keys : keys.replace("⇧⌘", "Ctrl+Shift+").replace("⌘", "Ctrl+")})`;
    b.setAttribute("aria-label", about);
  }
  if (mac) void invoke("show_undo", { undo, redo });
}
