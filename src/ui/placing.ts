// Places parts: one hangs on the pointer, and after each click the next one, until Escape. Which one that is, is in ../placing.ts.

import { invoke } from "@tauri-apps/api/core";
import type { Pane } from "../pane.ts";
import { Series, type What } from "../placing.ts";
import { letterOf } from "../symbol.ts";
import { type Unit, unplaced } from "../unplaced.ts";
import { paste, placeOther, usesOf } from "./clipboard.ts";
import { onUnit } from "./detail.ts";
import { showLayout } from "./layout.ts";
import { notice } from "./notice.ts";
import { panes, shown } from "./shown.ts";

/** Places a part. `first` is the unit to begin with, or else the next one that is free. With null it is a new part. */
export async function place(pane: Pane, what: What, first?: Unit | null): Promise<void> {
  const tab = shown, failed = (e: unknown) => notice(String(e), tab);
  const series = new Series(what, {
    missing: () => (tab.project ? unplaced(tab.project.sheets) : []),
    textOf: ({ ref, unit }) => invoke<string>("unit_to_place", { project: tab.path, file: pane.doc!.file, sheets: usesOf(tab, pane.doc!), reference: ref, unit }),
    change: (to) => void to.then(placeOther).catch(failed),
  });
  try {
    await paste(await series.first(first), pane, (placed) => series.next(placed));
  } catch (e) {
    failed(e);
  }
}

/** A unit of a part that is there, and then those that are still missing. There is no new part after that. */
export const placeUnit = (unit: Unit, pane: Pane = panes.schematic): Promise<void> => place(pane, { text: "", symbol: unit.symbol }, unit);
onUnit((unit) => {
  // The details can be those of a part on the board.
  if (shown.layout !== "both") showLayout("schematic");
  void placeUnit(unit);
});

/** "Unit B of 3", or with its own name. */
export const aboutUnit = (u: Unit): string => `${u.name ? `${u.name}, u` : "U"}nit ${letterOf(u.unit)} of ${u.of}`;
