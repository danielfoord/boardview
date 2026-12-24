// The bar that says what went wrong.

import { $ } from "./dom.ts";

export function notice(text: string): void {
  $("#notice").hidden = !text;
  $("#notice span").textContent = text;
}
$("#notice button").addEventListener("click", () => notice(""));
