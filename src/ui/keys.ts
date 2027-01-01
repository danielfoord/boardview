// The shortcuts that the user has chosen, and everything on the page that says one.

import { invoke } from "@tauri-apps/api/core";
import { accelerator, type Choice, COMMANDS, forMenu, keysOf, shown } from "../commands.ts";
import { mac } from "./dom.ts";

export let choice: Choice = { set: "own", changed: {} };
/** Such as "⌘S". Undefined for a command without a shortcut. */
export function keyOf(id: string): string | undefined {
  const [first] = keysOf(COMMANDS.find((c) => c.id === id)!, choice);
  return first && shown(first, mac);
}
/** Such as " (⌘S)", to put behind what a button does. */
export function hint(id: string): string {
  const key = keyOf(id);
  return key ? ` (${key})` : "";
}

const followers: (() => void)[] = [];
export function onKeys(follow: () => void): void {
  followers.push(follow);
  follow();
}
/** Puts the shortcut in the tooltip of each button that has one. */
onKeys(() => {
  for (const e of document.querySelectorAll<HTMLElement>("[data-keys]")) e.title = (e.dataset.about ??= e.title) + hint(e.dataset.keys!);
});

export async function choose(next: Choice, keep = true): Promise<void> {
  choice = next;
  for (const f of followers) f();
  // The page hears what is pressed before the menu does, which only shows them.
  if (mac) await invoke("show_keys", { keys: Object.fromEntries(COMMANDS.map((c) => [c.id, forMenu(c, choice)]).map(([id, keys]) => [id, keys && accelerator(keys)])) });
  if (keep) await invoke("set_keys", { keys: next });
}

/** Whether the user has ever chosen. */
export async function loadKeys(): Promise<boolean> {
  const kept = await invoke<Choice | null>("keys");
  await choose({ set: kept?.set === "kicad" ? "kicad" : "own", changed: kept?.changed ?? {} }, false);
  return kept !== null;
}
