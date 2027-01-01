// Asking before changes are lost.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { listed } from "../parts.ts";
import { ask, dialogOpen } from "./ask.ts";
import { nameOf, type Tab, tabs } from "./shown.ts";

/** Whether the tabs may go: they have nothing that isn't saved, or the user says so. */
export async function mayClose(closing: Tab[]): Promise<boolean> {
  const unsaved = closing.filter((t) => t.status.unsaved.length);
  if (!unsaved.length) return true;
  const names = listed(unsaved.map(nameOf));
  return (await ask(`Close ${names} without saving?`, "The changes since the last save will be lost.", { close: "Close Without Saving" })) !== null;
}

/** Rust doesn't end the app as long as something isn't saved. */
void listen("asked-to-close", async () => {
  if (!dialogOpen() && (await mayClose(tabs))) void invoke("close_anyway");
});
