// Which tool is in use, and the controls for the grid and the units in the status bar.

import { inMillimetres, type Kind, SIZES } from "../grid.ts";
import type { Pane, Tool } from "../pane.ts";
import { nextUnit } from "../units.ts";
import { hide, paint } from "./crosshair.ts";
import { toolIs } from "./doing.ts";
import { $, el } from "./dom.ts";
import { keep, measure, showPointAgain } from "./grid.ts";
import { look } from "./layers.ts";
import { current, onCurrentChange } from "./layout.ts";
import { selecting } from "./pointer.ts";
import { measuring, stopMeasuring } from "./ruler.ts";
import { select } from "./selection.ts";
import { panes, shown } from "./shown.ts";

const TOOLS = { select: selecting, measure: measuring } satisfies Record<string, (pane: Pane) => Tool>;
type Name = keyof typeof TOOLS;
let used: Name = "select";

export function use(name: Name): void {
  for (const pane of Object.values(panes)) pane.cancel(), pane.tool.cancel?.();
  stopMeasuring();
  used = name;
  for (const pane of Object.values(panes)) {
    const tool: Tool = TOOLS[name](pane);
    pane.tool = {
      ...tool,
      paint(ctx, pixel) {
        tool.paint?.(ctx, pixel);
        paint(pane, ctx, pixel);
      },
    };
    pane.draw();
  }
  document.body.dataset.tool = name;
  if (name === "measure") toolIs("Measure", "Click two points, or drag from one to the other");
  else toolIs("Select");
  $("#measure").setAttribute("aria-pressed", String(name === "measure"));
}
use("select");
/** Turns a tool on, or off again. */
export const toggle = (name: Name) => use(used === name ? "select" : name);

/** Goes back by one step: out of what was begun, out of the tool, to nothing selected, and then without the crosshair. */
export function back(): void {
  if (Object.values(panes).some((p) => p.cancel() || p.tool.cancel?.())) return;
  if (used !== "select") return use("select");
  if (shown.selection.length) select([]);
  else hide();
}

const sizes = $<HTMLSelectElement>("#grid");
const kindNow = (): Kind => (current() === panes.schematic ? "schematic" : "board");
/** Shows the sizes for the drawing that was used last. */
export function showGrid(): void {
  const kind = kindNow();
  if (sizes.dataset.kind !== kind) {
    const list = (unit: string, label: string) => el("optgroup", { label }, ...SIZES[kind].flatMap((s, n) => (s[1] === unit ? [el("option", { value: String(n) }, s.join(" "))] : [])));
    sizes.replaceChildren(...[list("mm", "Millimetres"), list("mil", "Mils")].filter((g) => g.childElementCount));
    sizes.dataset.kind = kind;
  }
  sizes.value = String(measure.size[kind]);
  $("#unit").textContent = measure.unit;
}
function setSize(kind: Kind, n: number): void {
  measure.size[kind] = n;
  after();
}
function after(): void {
  keep();
  showGrid();
  showPointAgain();
  look();
}
sizes.addEventListener("change", () => {
  setSize(sizes.dataset.kind as Kind, Number(sizes.value));
  // The keys are for the drawing again.
  sizes.blur();
});
onCurrentChange(showGrid);

/** To the next one in the same unit: 1 is finer, and -1 coarser. */
export function resize(by: 1 | -1): void {
  const kind = kindNow(), all = SIZES[kind], now = measure.size[kind], next = all[now + by];
  if (next && next[1] === all[now]![1] && inMillimetres(next) < inMillimetres(all[now]!) === by > 0) setSize(kind, now + by);
}
export function switchUnit(): void {
  measure.unit = nextUnit(measure.unit);
  after();
}
export function switchGrid(): void {
  measure.shows = !measure.shows;
  after();
}
