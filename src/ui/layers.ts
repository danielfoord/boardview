// The list of layers, and having the drawings follow it.

import { layerColour } from "../colours.ts";
import type { Doc } from "../types.ts";
import { $, el } from "./dom.ts";
import { gridOf, measure } from "./grid.ts";
import { page, panes, shown } from "./shown.ts";

const usually = (layer: string) => {
  if (/\.SilkS$/.test(layer)) return layer.startsWith(shown.flipped ? "B." : "F.");
  // The page around a board, unless there is nothing else to see.
  if (layer === "Drawing sheet") return !!shown.project?.board?.page;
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
  const board = shown.layout === "schematic" || shown.layout === "parts" ? null : shown.project?.board;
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

/** The layers that don't show. */
export const hiddenOf = (doc: Doc | null): Set<string> => new Set(!doc || doc.schematic ? [] : layersOf(doc).filter((l) => !isOn(l)));

/** Has both drawings follow the settings. */
export function look(): void {
  const { selection, selectedIn } = shown, net = selection.some((s) => s.type === "net");
  // Where something was clicked to edit it, what is around it has to be seen as well.
  for (const pane of Object.values(panes)) pane.set({ hidden: hiddenOf(pane.doc), selection, dim: net || !page.canEdit || pane !== selectedIn, theme: page.theme, grid: pane.doc && page.canEdit && measure.shows ? gridOf(pane.doc) : null });
}
