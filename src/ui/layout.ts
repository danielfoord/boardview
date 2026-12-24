// Which drawings show, how wide they are, and the side of the board.

import { $ } from "./dom.ts";
import { look, showLayers } from "./layers.ts";
import { type Layout, panes, shown } from "./shown.ts";

export function showLayout(next: Layout): void {
  shown.layout = next;
  localStorage.setItem("layout", shown.layout);
  for (const b of document.querySelectorAll<HTMLElement>("[data-layout]")) b.setAttribute("aria-pressed", String(b.dataset.layout === shown.layout));
  $("#board").hidden = shown.layout === "schematic";
  $("#schematic").hidden = shown.layout === "board";
  $("#split").hidden = shown.layout !== "both";
  $("#sides").hidden = shown.layout === "schematic";
  showLayers();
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
