// The tabs, one for each open project: opening, showing and closing them. As in StepView.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { hintsOf } from "../names.ts";
import { listed as namesOf } from "../parts.ts";
import { ask, dialogOpen } from "./ask.ts";
import { $, el } from "./dom.ts";
import { finished, save } from "./edit.ts";
import { field } from "./finder.ts";
import { hint } from "./keys.ts";
import { flip, showLayout } from "./layout.ts";
import { load, showProject } from "./load.ts";
import { showNotice } from "./notice.ts";
import { leave } from "./selection.ts";
import { bringToFront, type Folder, nameOf, newTab, panes, shown, type Tab, tabs } from "./shown.ts";
import { showStart } from "./start.ts";
import { showStatus } from "./status.ts";

/** Goes to the tab of a project, or opens one. */
export function openTab(folder: Folder, path: string): Tab {
  const open = tabs.find((t) => t.path === path);
  if (open) {
    activate(open);
    return open;
  }
  const tab = newTab(folder, path, shown), name = nameOf(tab);
  const close = el("button", { class: "icon", title: `Close${hint("close-tab")}`, "data-keys": "close-tab", "data-about": "Close", "aria-label": `Close ${name}` }, "×");
  close.addEventListener("click", (e) => {
    e.stopPropagation();
    void closeTab(tab);
  });
  tab.el.title = path;
  tab.el.append(el("span", { class: "name" }, name), el("span", { class: "hint name" }), el("span", { class: "unsaved", role: "img", "aria-label": "not saved", title: "Has changes that aren't saved", hidden: "" }), close);
  tab.el.addEventListener("click", () => activate(tab));
  // The middle button would scroll the row instead.
  tab.el.addEventListener("mousedown", (e) => e.button === 1 && e.preventDefault());
  tab.el.addEventListener("auxclick", (e) => e.button === 1 && void closeTab(tab));
  tabs.push(tab);
  $("#tab-list").append(tab.el);
  activate(tab);
  void load(tab);
  return tab;
}

function renderTabs(): void {
  $("#tabs").hidden = !tabs.length;
  const hints = hintsOf(tabs.map((t) => t.path));
  tabs.forEach((t, i) => {
    t.el.querySelector(".hint")!.textContent = hints[i]!;
    t.el.setAttribute("aria-selected", String(t === shown));
  });
}

let listed: Folder | null = null;

/** The projects of the folder that the tab in front was opened from. */
function renderProjects(): void {
  const { folder } = shown;
  $("#nav").hidden = !folder;
  // As long as it is the same list, the button that was used keeps the focus.
  if (folder !== listed)
    $("#projects").replaceChildren(
      ...(folder?.projects ?? []).map((p) => {
        const b = el("button", { "data-project": p.path, title: p.folder ? `${p.folder}/${p.name}` : p.name }, el("span", { class: "name" }, p.name));
        b.addEventListener("click", () => p.path !== shown.path && openTab(folder!, p.path));
        return b;
      }),
    );
  listed = folder;
  for (const b of document.querySelectorAll<HTMLElement>("#projects button")) b.toggleAttribute("aria-current", b.dataset.project === shown.path);
}

export function activate(tab: Tab): void {
  if (tab !== shown) {
    // The search is for what was in front.
    field.blur();
    for (const pane of Object.values(panes)) {
      leave(pane);
      pane.show(null);
    }
    bringToFront(tab);
  }
  renderTabs();
  renderProjects();
  showLayout(tab.layout);
  flip(tab.flipped);
  showProject();
  showNotice();
  showStatus();
  void getCurrentWindow().setTitle(tab.folder ? `${nameOf(tab)} — BoardView` : "BoardView");
  if (!tab.folder) return showStart();
  $("#empty").hidden = true;
  tab.el.scrollIntoView({ block: "nearest", inline: "nearest" });
  void invoke("remember_project", { folder: tab.folder.path, project: tab.path });
}

/** Whether the tabs may go: they have nothing that isn't saved, or the user has said what to do with it. */
async function mayClose(closing: Tab[]): Promise<boolean> {
  await finished();
  const unsaved = closing.filter((t) => t.status.unsaved.length);
  if (!unsaved.length) return true;
  const answer = await ask(`Save the changes to ${namesOf(unsaved.map(nameOf))}?`, "Without that, the changes since the last save will be lost.", { close: "Don’t Save", save: "Save" });
  if (answer !== "save") return answer !== null;
  for (const tab of unsaved)
    if (!(await save(tab))) {
      // It says why.
      if (tab !== shown) activate(tab);
      return false;
    }
  return true;
}

/** Rust doesn't end the app as long as something isn't saved. */
void listen("asked-to-close", async () => {
  if (!dialogOpen() && (await mayClose(tabs))) void invoke("close_anyway");
});

export async function closeTab(tab: Tab): Promise<void> {
  if (!(await mayClose([tab]))) return;
  const i = tabs.indexOf(tab);
  if (i < 0) return;
  tabs.splice(i, 1);
  // It may still be loading.
  tab.turn++;
  tab.el.remove();
  void invoke("close_project", { path: tab.path });
  if (tab === shown) activate(tabs[i] ?? tabs.at(-1) ?? newTab(null, "", tab));
  else renderTabs();
}

/** Moves along the row, and from its end to the start. */
export function cycle(by: number): void {
  const i = tabs.indexOf(shown);
  if (tabs.length > 1) activate(tabs[(i + by + tabs.length) % tabs.length]!);
}
