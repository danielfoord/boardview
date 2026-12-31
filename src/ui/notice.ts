// The bar that says what went wrong. Each tab has its own.

import { $ } from "./dom.ts";
import { shown } from "./shown.ts";

export function showNotice(): void {
  $("#notice").hidden = !shown.notice;
  $("#notice span").textContent = shown.notice;
}

export function notice(text: string, tab = shown): void {
  tab.notice = text;
  showNotice();
}
$("#notice button").addEventListener("click", () => notice(""));
