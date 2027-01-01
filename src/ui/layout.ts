// Which drawings show, how wide they are, and the side of the board.

import type { Pane } from "../pane.ts";
import { $ } from "./dom.ts";
import { showKinds } from "./kinds.ts";
import { look, showLayers } from "./layers.ts";
import { type Layout, panes, shown } from "./shown.ts";

let used: Pane = panes.board;
/** The drawing that was used last, if it shows. */
export const current = () => (shown.layout === "both" || shown.layout === "parts" ? used : panes[shown.layout]);
const followers: (() => void)[] = [];
export const onCurrentChange = (follow: () => void): void => void followers.push(follow);
export function use(pane: Pane): void {
  used = pane;
  for (const f of followers) f();
}
for (const pane of Object.values(panes)) for (const on of ["pointerdown", "focusin"]) $(pane === panes.board ? "#board" : "#schematic").addEventListener(on, () => use(pane));

export function showLayout(next: Layout): void {
  shown.layout = next;
  // It starts with a drawing.
  if (next !== "parts") localStorage.setItem("layout", next);
  for (const b of document.querySelectorAll<HTMLElement>("[data-layout]")) b.setAttribute("aria-pressed", String(b.dataset.layout === shown.layout));
  const table = next === "parts";
  $("#board").hidden = table || next === "schematic";
  $("#schematic").hidden = table || next === "board";
  $("#parts").hidden = !table;
  for (const tool of ["#fit", "#measure"]) $(tool).hidden = table;
  document.body.dataset.layout = next;
  $("#split").hidden = shown.layout !== "both";
  $("#sides").hidden = table || next === "schematic";
  showLayers();
  showKinds();
  for (const f of followers) f();
}

export function flip(back: boolean): void {
  shown.flipped = back;
  for (const b of document.querySelectorAll<HTMLElement>("[data-side]")) b.setAttribute("aria-pressed", String((b.dataset.side === "back") === back));
  panes.board.flip(back);
  showLayers();
  look();
}

$("#split").addEventListener("pointerdown", (e) => {
  const split = e.currentTarget as HTMLElement, main = $("#main").getBoundingClientRect();
  split.setPointerCapture(e.pointerId);
  const drag = (e: PointerEvent) => {
    const part = Math.max(0.15, Math.min(0.85, (e.clientX - main.left) / main.width));
    $("#board").style.flexGrow = String(part);
    $("#schematic").style.flexGrow = String(1 - part);
  };
  split.addEventListener("pointermove", drag);
  split.addEventListener("lostpointercapture", () => split.removeEventListener("pointermove", drag), { once: true });
});
