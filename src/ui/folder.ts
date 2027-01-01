// Opening folders and links.

import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import type { Link } from "../link.ts";
import { $, log } from "./dom.ts";
import { load } from "./load.ts";
import { notice } from "./notice.ts";
import { type Folder, shown, tabs } from "./shown.ts";
import { showRecent, showStart } from "./start.ts";
import { openTab } from "./tabs.ts";

export type Asked = { open: Link } | { refused: string };
let started = false;

/** Links that came in. The first time there is an answer without any too: then it is the last folder. */
export async function openLinks(links: Asked[]): Promise<void> {
  const first = !started, wanted = links.flatMap((l) => ("open" in l ? [l.open] : [])), refused = links.flatMap((l) => ("refused" in l ? [l.refused] : []));
  started = true;
  const failed: string[] = [];
  for (const link of wanted) await openLink(link).catch((e) => failed.push(String(e)));
  if (first && !wanted.length) {
    await invoke<Folder | null>("first_folder").then((f) => f && showFolder(f), (e) => failed.push(String(e)));
  }
  if (first && !tabs.length && $("#empty").hidden) showStart();
  const lost = first ? await invoke<string[]>("unsaved_elsewhere", { project: shown.path || null }) : [];
  if (lost.length) failed.push(`BoardView ended before changes to other projects were saved. Open them to restore the changes:`, ...lost);
  for (const why of refused) log(`refused a link: ${why}`);
  if (failed.length || refused.length) notice([...failed, ...refused].join("\n"));
}

async function openLink(link: Link): Promise<void> {
  // The folder stays if the project is in it.
  const known = [shown, ...tabs].find((t) => t.folder?.projects.some((p) => p.path === link.project));
  const path = known ? known.folder!.path : link.project.replace(/[\\/][^\\/]*$/, "") || "/";
  showFolder(await invoke<Folder>("open_folder", { path, project: link.project }), link);
}

function showFolder(next: Folder, link: Link | null = null): void {
  if (!next.project) {
    const none = `There are no KiCad projects in ${next.name}.`;
    log(`showing no projects in ${next.name}`);
    return tabs.length ? notice(none) : showStart(none);
  }
  for (const t of tabs) if (t.path === next.project || (t.folder!.path === next.path && next.projects.some((p) => p.path === t.path))) t.folder = next;
  const again = tabs.some((t) => t.path === next.project), tab = openTab(next, next.project);
  tab.link = link;
  if (again) void load(tab);
}

/** Shows a project that was just made, in the folder that is open if it is in there. */
export async function openMade(project: string): Promise<void> {
  const folder = [shown, ...tabs].map((t) => t.folder?.path).find((f) => f && (project.startsWith(`${f}/`) || project.startsWith(`${f}\\`)));
  try {
    showFolder(await invoke<Folder>("open_folder", { path: folder ?? (project.replace(/[\\/][^\\/]*$/, "") || "/"), project }));
  } catch (e) {
    notice(String(e));
  }
}

export async function openFolder(path: string): Promise<void> {
  // One that is open already goes on with what it shows.
  const open = [shown, ...tabs].find((t) => t.folder?.path === path);
  try {
    showFolder(await invoke<Folder>("open_folder", { path, project: open?.path }));
  } catch (e) {
    notice(String(e));
    if (!tabs.length) void showRecent();
  }
}
$("#recent ul").addEventListener("click", (e) => {
  const path = (e.target as HTMLElement).closest<HTMLElement>("[data-folder]")?.dataset.folder;
  if (path) void openFolder(path);
});

export async function choose(): Promise<void> {
  const chosen = await open({ directory: true, title: "Open a folder with KiCad projects", ...(shown.folder && { defaultPath: shown.folder.path }) });
  if (chosen) await openFolder(chosen);
}
