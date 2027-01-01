// Edits of the project in front, and saving them. Rust makes them and says what has changed, and the drawings follow.

import { invoke } from "@tauri-apps/api/core";
import type { Act } from "../acts.ts";
import { listed, renamed } from "../parts.ts";
import { openProject, type Patch, type Project } from "../project.ts";
import { ask } from "./ask.ts";
import { $, log } from "./dom.ts";
import { onFieldChange } from "./fields.ts";
import { showProject } from "./load.ts";
import { notice } from "./notice.ts";
import { inTurn, shown, type Status, type Tab } from "./shown.ts";
import { fileName, showStatus } from "./status.ts";

interface Done {
  edits: Patch[];
  pieces: [file: string, count: number][];
  status: Status;
}

/** Edits, and asks first if somebody else has a file open. Null if the user would rather not. */
async function edit(tab: Tab, command: string, args: Record<string, unknown>): Promise<Done | null> {
  const run = () => invoke<Done>(command, { project: tab.path, ...args });
  try {
    return await run();
  } catch (e) {
    const held = (e as { held?: string }).held;
    if (!held) throw e;
    log(`asked: ${held}`);
    const text = `${held}.\n\nWho saves last undoes the work of the other, so close it there first. If nobody has it open any more, KiCad has left its mark behind, and you can go on.`;
    if (!(await ask("Edit a file that is open elsewhere?", text, { anyway: "Edit Anyway" }))) return null;
    await invoke("edit_anyway", { project: tab.path });
    return run();
  }
}

const drawingsOf = ({ sheets, board }: Project) => [...sheets, ...(board ? [board] : [])];

let finish = async (): Promise<void> => {};
/** What was begun with the arrow keys is done before anything else is. */
export const onOtherEdit = (then: typeof finish): void => void (finish = then);
export const finished = (): Promise<void> => finish();

const run = async (tab: Tab, command: string, args: Record<string, unknown> = {}): Promise<void> => {
  const why = await change(tab, command, args);
  if (why) notice(why, tab);
};

/** Gives back why it can't be done, or nothing. */
export async function change(tab: Tab, command: string, args: Record<string, unknown> = {}): Promise<string> {
  if (command !== "act") await finish();
  let why = "";
  await inTurn(tab, async () => {
    if (!tab.files) return void (why = "Nothing can be edited until every file of the project can be read.");
    // The changes are to the user's version.
    if (tab.mine) [tab.project, tab.mine] = [tab.mine, null];
    try {
      const done = await edit(tab, command, args);
      if (done) {
        tab.status = done.status;
        if (done.edits.length) {
          await tab.files.patch(done.edits, done.pieces);
          const before = tab.project;
          tab.project = await openProject(tab.path, tab.files);
          // A part that has another reference now is still selected.
          if (before) tab.selection = renamed(drawingsOf(before), drawingsOf(tab.project), tab.selection);
        }
        log(`${command}: ${done.edits.length} ${done.edits.length === 1 ? "edit" : "edits"}, ${done.status.unsaved.length} unsaved`);
      }
    } catch (e) {
      why = String(e);
    }
    showStatus(tab);
    if (tab === shown) showProject();
  });
  return why;
}

/** `name` is what it is called, to undo it. */
export const act = (tab: Tab, name: string, file: string, acts: Act[]): Promise<void> => run(tab, "act", { name, file, acts });

onFieldChange((tab, change) => run(tab, "sets" in change ? "set_fields" : "set_reference", { ...change }));

export const undo = () => void run(shown, "undo");
export const redo = () => void run(shown, "redo");

$("#restore").addEventListener("click", async () => {
  const tab = shown;
  if (!tab.offer) return;
  await run(tab, "restore", { record: tab.offer.record });
  if (!tab.status.unsaved.length) return;
  // There can be more, from a crash before that one. They are offered the next time.
  tab.offer = null;
  showStatus(tab);
});
$("#not-now").addEventListener("click", () => {
  shown.offer = false;
  showStatus();
});

/** Whether everything is saved now. If not, the tab says why. */
export async function save(tab = shown): Promise<boolean> {
  // What is still being typed belongs to it, and what the arrow keys began.
  if (tab === shown) (document.activeElement as HTMLElement | null)?.blur();
  await finish();
  await inTurn(tab, async () => {
    const { unsaved } = tab.status;
    if (!unsaved.length) return;
    try {
      const { status, why } = await invoke<{ status: Status; why: string | null }>("save_project", { project: tab.path });
      tab.status = status;
      notice([...(tab.project?.problems ?? []), ...(why ? [why] : [])].join("\n"), tab);
      if (!status.unsaved.length) tab.offer = null;
      if (!why && !status.changed.length) log(`saved ${listed(unsaved.map(fileName))}`);
      else log(`not saved: ${why ?? `${listed(status.changed.map(fileName))} changed meanwhile`}`);
    } catch (e) {
      notice(String(e), tab);
    }
    showStatus(tab);
  });
  return !tab.status.unsaved.length;
}
