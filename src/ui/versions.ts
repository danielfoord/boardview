// Choosing between the user's version and the one on the disk, once another program has changed a file too.

import { invoke } from "@tauri-apps/api/core";
import { openProject } from "../project.ts";
import { ask } from "./ask.ts";
import { $, log } from "./dom.ts";
import { load, showProject } from "./load.ts";
import { notice } from "./notice.ts";
import { inTurn, shown, type Status } from "./shown.ts";
import { showStatus } from "./status.ts";

/** Has the drawings show one or the other, at the same place. */
function look(theirs: boolean): void {
  const tab = shown;
  void inTurn(tab, async () => {
    if (theirs === !!tab.mine || !tab.status.changed.length) return;
    if (theirs) {
      const other = await openProject(tab.path, (path) => invoke<ArrayBuffer>("read_disk", { path }));
      [tab.mine, tab.project] = [tab.project, other];
      notice(other.problems.join("\n"), tab);
    } else {
      [tab.project, tab.mine] = [tab.mine, null];
      notice(tab.project!.problems.join("\n"), tab);
    }
    log(`showing ${theirs ? "the version on the disk" : "the user's version"}`);
    showStatus(tab);
    if (tab === shown) showProject();
  });
}
for (const b of document.querySelectorAll<HTMLElement>("[data-version]")) b.addEventListener("click", () => look(b.dataset.version === "theirs"));

$("#keep-mine").addEventListener("click", () => {
  const tab = shown;
  look(false);
  void inTurn(tab, async () => {
    tab.status = await invoke<Status>("keep_mine", { project: tab.path });
    log("goes on with the user's version");
    showStatus(tab);
  });
});

$("#take-theirs").addEventListener("click", async () => {
  const tab = shown;
  if (!(await ask("Go on with the version on the disk?", "All changes to this project since you last saved it here will be undone. BoardView keeps a copy of your version.", { take: "Use That Version" }))) return;
  try {
    await invoke("take_theirs", { project: tab.path });
    log("goes on with the version on the disk");
    await load(tab);
  } catch (e) {
    notice(String(e), tab);
  }
});
