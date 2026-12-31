// The list of layers, and having the drawings follow it.

import { layerColour } from "../colours.ts";
import type { Doc } from "../types.ts";
import { $, el } from "./dom.ts";
import { page, panes, shown } from "./shown.ts";

const usually = (layer: string) => {
  if (/\.SilkS$/.test(layer)) return layer.startsWith(shown.flipped ? "B." : "F.");
  return !/Mask|Paste|Fab|CrtYd|Adhes|User|Margin/.test(layer);
};
export const isOn = (layer: string) => shown.turned.get(layer) ?? usually(layer);
const LAST = ["Pads", "Vias", "Zones", "References"];

/** Copper from front to back, what is on the copper, and the rest. */
export function layersOf(board: Doc): string[] {
  const has = new Set(board.layers), others = board.layers.filter((l) => !board.copper.includes(l) && !LAST.includes(l));
  return [...board.copper, ...LAST.filter((l) => has.has(l) || l === "Zones" || l === "References"), ...others.sort((a, b) => Number(usually(b)) - Number(usually(a)) || a.localeCompare(b))];
}

export function showLayers(): void {
  const board = shown.layout === "schematic" ? null : shown.project?.board;
  $("#layers-head").hidden = !board;
  $("#layers").replaceChildren(
    ...(board ? layersOf(board) : []).map((layer) => {
      const box = el("input", { type: "checkbox" }) as HTMLInputElement, swatch = el("i");
      box.checked = isOn(layer);
      box.addEventListener("change", () => {
        shown.turned.set(layer, box.checked);
        look();
      });
      if (layer === "Zones" || layer === "References") swatch.style.visibility = "hidden";
      else swatch.style.background = layerColour(layer, page.theme);
      return el("label", {}, box, swatch, el("span", { class: "name" }, board!.names?.[layer] ?? layer));
    }),
  );
}

/** Has both drawings follow the settings. */
export function look(): void {
  const board = shown.project?.board;
  const hidden = new Set(board ? layersOf(board).filter((l) => !isOn(l)) : []);
  panes.board.set({ hidden, selection: shown.selection, theme: page.theme });
  panes.schematic.set({ hidden: new Set(), selection: shown.selection, theme: page.theme });
}
