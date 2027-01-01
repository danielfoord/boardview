// Edits of the project in front. Rust makes them and says what has changed, and the drawings follow.

import { invoke } from "@tauri-apps/api/core";
import { openProject, type Patch } from "../project.ts";
import { log } from "./dom.ts";
import { onFieldChange } from "./fields.ts";
import { showProject } from "./load.ts";
import { notice } from "./notice.ts";
import { inTurn, shown, type Status, type Tab } from "./shown.ts";
import { showStatus } from "./status.ts";

interface Done {
  edits: Patch[];
  pieces: [file: string, count: number][];
  status: Status;
}

function run(tab: Tab, command: string, args: Record<string, unknown> = {}): Promise<void> {
  return inTurn(tab, async () => {
    if (!tab.files) return notice("Nothing can be edited until every file of the project can be read.", tab);
    try {
      const { edits, pieces, status } = await invoke<Done>(command, { project: tab.path, ...args });
      tab.status = status;
      if (edits.length) {
        await tab.files.patch(edits, pieces);
        tab.project = await openProject(tab.path, tab.files);
      }
      log(`${command}: ${edits.length} ${edits.length === 1 ? "edit" : "edits"}, ${status.unsaved.length} unsaved`);
    } catch (e) {
      notice(String(e), tab);
    }
    showStatus(tab);
    if (tab === shown) showProject();
  });
}

onFieldChange((tab, change) => void run(tab, "set_part_field", { ...change }));

export const undo = () => void run(shown, "undo");
export const redo = () => void run(shown, "redo");
