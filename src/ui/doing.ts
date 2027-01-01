// What the pointer does now, in the status bar: the tool, or what was begun with it.

import { $ } from "./dom.ts";

type What = [name: string, hint?: string];
let tool: What = ["Select"], begun: What | null = null, hand = false;

function show(): void {
  const [name, hint = ""] = hand ? (["Move the Drawing"] as What) : (begun ?? tool);
  $("#doing b").textContent = name;
  $("#doing span").textContent = hint;
}
export const toolIs = (...what: What): void => void ((tool = what), show());
/** Call with nothing once it has ended. */
export const begin = (...what: What | []): void => void ((begun = what.length ? what : null), show());
export const handIs = (on: boolean): void => void ((hand = on), show());
