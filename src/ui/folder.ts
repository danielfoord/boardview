// Opening folders and links, and the start card.

import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open } from "@tauri-apps/plugin-dialog";
import type { Link } from "../link.ts";
import { $, el, log } from "./dom.ts";
import { load } from "./load.ts";
import { notice } from "./notice.ts";
import { select } from "./selection.ts";
import { type Folder, panes, shown } from "./shown.ts";

export type Asked = { open: Link } | { refused: string };
let started = false;

/** Links that came in. The first time there is an answer without any too: then it is the last folder. */
export async function openLinks(links: Asked[]): Promise<void> {
  const first = !started, last = links.at(-1);
  started = true;
  const link = last && "open" in last ? last.open : null;
  try {
    if (link) {
      // The folder stays if the project is in it.
      const known = shown.folder?.projects.some((p) => p.path === link.project), path = known ? shown.folder!.path : link.project.replace(/[\\/][^\\/]*$/, "") || "/";
      showFolder(await invoke<Folder>("open_folder", { path, project: link.project }), false, link);
    } else if (first) await invoke<Folder | null>("first_folder").then((f) => showFolder(f));
  } catch (e) {
    if (first) showFolder(null);
    notice(String(e));
  }
  if (last && "refused" in last) {
    if (first) shown.refused = last.refused;
    notice(last.refused);
    log(`refused a link: ${last.refused}`);
  }
}

function showFolder(next: Folder | null, keep = false, link: Link | null = null): void {
  shown.folder = next;
  const some = Boolean(next?.projects.length);
  $("#nav").hidden = !some;
  $("#empty").hidden = some;
  $("#empty p").textContent = next ? `There are no KiCad projects in ${next.name}.` : "";
  if (!some) void showRecent();
  void getCurrentWindow().setTitle(next ? `${next.name} — BoardView` : "BoardView");
  $("#projects").replaceChildren(
    ...(next?.projects ?? []).map((p) => {
      const b = el("button", { "data-project": p.path, title: p.folder ? `${p.folder}/${p.name}` : p.name }, el("span", { class: "name" }, p.name));
      b.addEventListener("click", () => p.path !== shown.path && void load(p.path));
      return b;
    }),
  );
  if (!next?.project) {
    shown.project = null;
    shown.path = "";
    select(null);
    notice("");
    $("#about").textContent = "";
    for (const pane of Object.values(panes)) pane.show(null);
    if (next) log(`showing no projects in ${next.name}`);
    return;
  }
  void load(next.project, keep && next.project === shown.path, link);
}

/** On the start card. Folders that are gone are not among them. */
async function showRecent(): Promise<void> {
  const recent = await invoke<{ path: string; name: string; within: string }[]>("recent_folders");
  $("#recent").hidden = !recent.length;
  $("#recent ul").replaceChildren(
    ...recent.map(({ path, name, within }) => {
      const b = el("button", { title: path }, el("span", { class: "name" }, name), el("span", { class: "muted name" }, within));
      b.addEventListener("click", () => void openFolder(path));
      return el("li", {}, b);
    }),
  );
}
$("#recent .small").addEventListener("click", () => void invoke("clear_recent_folders").then(showRecent, (e) => notice(String(e))));

export async function openFolder(from: string): Promise<void> {
  try {
    showFolder(await invoke<Folder>("open_folder", { path: from }), from === shown.folder?.path);
  } catch (e) {
    notice(String(e));
    if (!$("#empty").hidden) void showRecent();
  }
}

export async function choose(): Promise<void> {
  const chosen = await open({ directory: true, title: "Open a folder with KiCad projects", ...(shown.folder && { defaultPath: shown.folder.path }) });
  if (chosen) await openFolder(chosen);
}
