// The start card, for when nothing is open.

import { invoke } from "@tauri-apps/api/core";
import { $, el } from "./dom.ts";
import { notice } from "./notice.ts";

/** Folders that are gone are not among them. A click on one is up to folder.ts. */
export async function showRecent(): Promise<void> {
  const recent = await invoke<{ path: string; name: string; within: string }[]>("recent_folders");
  $("#recent").hidden = !recent.length;
  $("#recent ul").replaceChildren(
    ...recent.map(({ path, name, within }) => el("li", {}, el("button", { title: path, "data-folder": path }, el("span", { class: "name" }, name), el("span", { class: "muted name" }, within)))),
  );
}

export function showStart(why = ""): void {
  $("#empty").hidden = false;
  $("#empty p").textContent = why;
  void showRecent();
}
$("#recent .small").addEventListener("click", () => void invoke("clear_recent_folders").then(showRecent, (e) => notice(String(e))));
